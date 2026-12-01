//! Only platform headings and playable titles leave the card. Local row indices never do.
use super::{clean_title, public_game_title, public_title, Result};
use crate::{
    browse::{Kind, Launch},
    explore::Catalogue,
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    ffi::{OsStr, OsString},
    fs,
    io::ErrorKind,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex, Weak,
    },
};

type Platforms = BTreeMap<String, BTreeMap<String, Vec<usize>>>;
#[cfg(test)]
mod tests;
#[derive(Serialize, Deserialize)]
struct Saved {
    revision: String,
    platforms: Platforms,
}

pub(super) struct Export {
    pub text: String,
    pub digest: String,
    pub count: usize,
    pub platforms: Platforms,
    pub(super) played: HashSet<usize>,
    pub(super) history_error: Option<String>,
    pub(super) history_text: String,
    pub(super) history_digest: String,
}

impl Export {
    pub(super) fn new(platforms: Platforms) -> Result<Self> {
        let mut text = String::new();
        let mut count = 0;
        for (system, titles) in &platforms {
            if !text.is_empty() {
                text.push('\n');
            }
            text.push('[');
            text.push_str(system);
            text.push_str("]\n");
            for title in titles.keys() {
                text.push_str(title);
                text.push('\n');
                count += 1;
            }
        }
        if count == 0 {
            return Err("No installed indexed games to explore.".into());
        }
        let digest = super::hex(&Sha256::digest(text.as_bytes()));
        let history_text = serde_json::json!({"played":{}}).to_string();
        Ok(Self {
            text,
            digest,
            count,
            platforms,
            played: HashSet::new(),
            history_error: None,
            history_digest: super::hex(&Sha256::digest(history_text.as_bytes())),
            history_text,
        })
    }
    /// Build this separately from the catalogue file. A launch changes the
    /// marks, never the identity of the title file held by the provider.
    fn read_history(&mut self, catalogue: &Catalogue, stop: &AtomicBool) -> Result<()> {
        self.history_error.clone_from(&catalogue.played_error);
        self.history_text = if self.history_error.is_some() {
            serde_json::json!({"available":false}).to_string()
        } else {
            let mut played_titles = 0;
            for titles in self.platforms.values() {
                for ids in titles.values() {
                    if stop.load(Ordering::Relaxed) {
                        return Err("Request cancelled.".into());
                    }
                    if ids.iter().any(|&id| catalogue.entries[id].played) {
                        self.played.insert(ids[0]);
                        played_titles += 1;
                    }
                }
            }
            let list_played = played_titles <= self.count - played_titles;
            let mut names = BTreeMap::<&str, Vec<&str>>::new();
            for (system, titles) in &self.platforms {
                for (title, ids) in titles {
                    if stop.load(Ordering::Relaxed) {
                        return Err("Request cancelled.".into());
                    }
                    if self.played.contains(&ids[0]) == list_played {
                        names.entry(system).or_default().push(title);
                    }
                }
            }
            if list_played {
                serde_json::json!({"played":names})
            } else {
                serde_json::json!({"unplayed":names})
            }
            .to_string()
        };
        self.history_digest = super::hex(&Sha256::digest(self.history_text.as_bytes()));
        Ok(())
    }
    pub fn lookup(&self, system: &str, title: &str) -> Option<usize> {
        self.platforms.get(system)?.get(title)?.first().copied()
    }
    pub(super) fn matched_pick(&self, system: &str, title: &str) -> Option<(&str, &str, usize)> {
        // Prefer literal spelling. A case-only variation is safe only when the
        // complete name identifies one entry; never remove title punctuation or a variant.
        fn spelling<'a, V>(
            map: &'a BTreeMap<String, V>,
            text: &str,
        ) -> Option<(&'a String, &'a V)> {
            if let Some(exact) = map.get_key_value(text) {
                return Some(exact);
            }
            let mut possible = map.iter().filter(|(key, _)| key.eq_ignore_ascii_case(text));
            let only = possible.next()?;
            possible.next().is_none().then_some(only)
        }
        let (platform, titles) = spelling(&self.platforms, system).or_else(|| {
            let heading = system.strip_prefix('[')?.strip_suffix(']')?;
            spelling(&self.platforms, heading)
        })?;
        let (name, ids) = spelling(titles, title)?;
        Some((platform, name, *ids.first()?))
    }
}

type Last = Option<(Weak<Catalogue>, Arc<Export>)>;
#[derive(Clone, Default)]
pub(crate) struct ExportCache(Arc<Mutex<Last>>, Arc<Mutex<()>>);
impl ExportCache {
    pub(super) fn serial(&self) -> Arc<Mutex<()>> {
        Arc::clone(&self.1)
    }
    pub(super) fn get(
        &self,
        catalogue: &Arc<Catalogue>,
        dir: &Path,
        stop: &AtomicBool,
        mut progress: impl FnMut(usize, usize),
    ) -> Result<Arc<Export>> {
        let mut last = self
            .0
            .lock()
            .map_err(|_| "Cannot access the AI catalogue cache.")?;
        if let Some((prev, e)) = &*last {
            if prev.ptr_eq(&Arc::downgrade(catalogue)) {
                return Ok(Arc::clone(e));
            }
        }
        let path = dir.join("ai-catalogue-v1.bin");
        let mut h = Sha256::new();
        // Naming changes invalidate the export without forcing a library-index rebuild.
        h.update(b"discovery-title-rules:5\0");
        for (s, sig) in catalogue.export_sources() {
            h.update(s);
            h.update([0]);
            h.update(sig);
            h.update([0]);
        }
        for e in &catalogue.entries {
            if stop.load(Ordering::Relaxed) {
                return Err("Request cancelled.".into());
            }
            h.update(e.key());
            h.update([0]);
            h.update(e.guide_title());
            h.update([0]);
        }
        let revision = super::hex(&h.finalize());
        let cached=match fs::read(&path) {
            Ok(b)=>Some(postcard::from_bytes::<Saved>(&b).map_err(|_|"Invalid saved AI catalogue. Remove ai-catalogue-v1.bin from the Degauss cache and retry.")?),
            Err(e) if e.kind()==ErrorKind::NotFound=>None,
            Err(e)=>return Err(format!("Cannot read the AI catalogue cache: {e}")),
        };
        let platforms = match cached {
            Some(s) if s.revision == revision => {
                if !s.platforms.iter().all(|(system, p)| {
                    p.values().all(|ids| {
                        !ids.is_empty()
                            && ids.iter().all(|i| {
                                catalogue.entries.get(*i).is_some_and(|e| {
                                    public_title(&e.system) == *system
                                        && matches!(e.row.kind, Kind::Play(_))
                                })
                            })
                    })
                }) {
                    return Err("Invalid row in the saved AI catalogue. Remove ai-catalogue-v1.bin from the Degauss cache and retry.".into());
                }
                s.platforms
            }
            _ => {
                progress(0, 0);
                let platforms = build(catalogue, stop, &mut progress)?;
                let saved = Saved {
                    revision,
                    platforms,
                };
                let bytes = postcard::to_stdvec(&saved)
                    .map_err(|e| format!("Cannot encode the AI catalogue: {e}"))?;
                fs::create_dir_all(dir)
                    .map_err(|e| format!("Cannot create the AI catalogue cache: {e}"))?;
                crate::scraper::atomic_write(&path, &bytes, "AI catalogue")
                    .map_err(|e| e.detail)?;
                saved.platforms
            }
        };
        let mut export = Export::new(platforms)?;
        export.read_history(catalogue, stop)?;
        let export = Arc::new(export);
        *last = Some((Arc::downgrade(catalogue), Arc::clone(&export)));
        Ok(export)
    }
}
fn missing(e: &std::io::Error) -> bool {
    matches!(e.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory)
}
#[derive(Clone, Eq, PartialEq, Hash, Ord, PartialOrd)]
enum FileId {
    #[cfg(unix)]
    Inode(u64, u64),
    Path(Arc<Path>),
}
#[derive(Clone)]
struct Target {
    id: FileId,
    stem: String,
    link: bool,
}
fn stem(p: &Path) -> String {
    clean_title(&p.file_stem().unwrap_or_default().to_string_lossy())
}

// Directory-entry inode numbers are not file identities on exFAT. Use the real
// pathname for a single-link file. Only genuine hard links use stat's inode as their identity.
// A case-insensitive mount may accept two spellings of the same canonical path.
// Compare those live files rather than merging distinct names on case-sensitive media.
type Spellings = HashMap<String, Vec<Arc<Path>>>;
fn physical_target(
    real: PathBuf,
    link: bool,
    spellings: &mut Spellings,
    listed_on_exfat: bool,
) -> Result<Option<Target>> {
    let stem = stem(&real);
    let paths = spellings
        .entry(real.to_string_lossy().to_lowercase())
        .or_default();
    if let Some(path) = paths.iter().find(|p| p.as_ref() == real) {
        return Ok(Some(Target {
            id: FileId::Path(path.clone()),
            stem,
            link,
        }));
    }
    // MiSTer's exFAT readdir distinguishes regular files from symbolic links;
    // exFAT has no hard links. A second pathname lookup adds no information for
    // an unambiguous regular entry. Case aliases and link targets still use stat.
    if !listed_on_exfat || !paths.is_empty() {
        let m = match fs::metadata(&real) {
            Ok(v) => v,
            Err(e) if missing(&e) => return Ok(None),
            Err(e) => return Err(format!("Cannot inspect indexed game: {e}")),
        };
        if !m.is_file() {
            return Ok(None);
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            if m.nlink() > 1 && m.ino() != 0 {
                return Ok(Some(Target {
                    id: FileId::Inode(m.dev(), m.ino()),
                    stem,
                    link,
                }));
            }
            for path in paths.iter() {
                let original = match fs::metadata(path) {
                    Ok(v) => v,
                    Err(e) if missing(&e) => continue,
                    Err(e) => return Err(format!("Cannot inspect indexed game: {e}")),
                };
                if m.ino() != 0 && (original.dev(), original.ino()) == (m.dev(), m.ino()) {
                    return Ok(Some(Target {
                        id: FileId::Path(path.clone()),
                        stem,
                        link,
                    }));
                }
            }
        }
    }
    let path: Arc<Path> = real.into();
    paths.push(path.clone());
    Ok(Some(Target {
        id: FileId::Path(path),
        stem,
        link,
    }))
}
fn metadata_target(p: &Path, link: bool, spellings: &mut Spellings) -> Result<Option<Target>> {
    let real = match fs::canonicalize(p) {
        Ok(v) => v,
        Err(e) if missing(&e) => return Ok(None),
        Err(e) => return Err(format!("Cannot resolve indexed game: {e}")),
    };
    physical_target(real, link, spellings, false)
}
fn resolve(
    paths: HashSet<PathBuf>,
    stop: &AtomicBool,
    progress: &mut impl FnMut(usize, usize),
) -> Result<HashMap<PathBuf, Target>> {
    if paths.is_empty() {
        return Ok(HashMap::new());
    }
    #[cfg(target_os = "linux")]
    let roots = crate::storage::Mounts::read(Path::new("/proc/self/mountinfo"))
        .map_err(|e| e.to_string())?
        .flat_exfat_roots();
    #[cfg(not(target_os = "linux"))]
    let roots = Vec::new();
    resolve_entries(paths, stop, &roots, progress)
}
fn resolve_entries(
    paths: HashSet<PathBuf>,
    stop: &AtomicBool,
    flat_exfat: &[PathBuf],
    progress: &mut impl FnMut(usize, usize),
) -> Result<HashMap<PathBuf, Target>> {
    let mut dirs: HashMap<PathBuf, HashSet<OsString>> = HashMap::new();
    for p in paths {
        if let (Some(d), Some(n)) = (p.parent(), p.file_name()) {
            dirs.entry(d.to_owned()).or_default().insert(n.to_owned());
        }
    }
    let mut out = HashMap::new();
    let mut spellings = Spellings::new();
    let total = dirs.len();
    let mut last_percent = None;
    for (done, (d, mut wanted)) in dirs.into_iter().enumerate() {
        if stop.load(Ordering::Relaxed) {
            return Err("Request cancelled.".into());
        }
        let percent = done.saturating_mul(100) / total;
        if last_percent != Some(percent) {
            last_percent = Some(percent);
            progress(done, total);
        }
        let ls = match fs::read_dir(&d) {
            Ok(ls) => ls,
            Err(e) if missing(&e) => continue,
            Err(e) => return Err(format!("Cannot read game directory: {e}")),
        };
        let real_dir =
            fs::canonicalize(&d).map_err(|e| format!("Cannot resolve game directory: {e}"))?;
        let listed_on_exfat = flat_exfat.iter().any(|root| real_dir.starts_with(root));
        for de in ls {
            if wanted.is_empty() {
                break;
            }
            if stop.load(Ordering::Relaxed) {
                return Err("Request cancelled.".into());
            }
            let de = de.map_err(|e| format!("Cannot read game directory entry: {e}"))?;
            if !wanted.remove(&de.file_name()) {
                continue;
            }
            let p = de.path();
            let ty = match de.file_type() {
                Ok(t) => t,
                Err(e) if missing(&e) => continue,
                Err(e) => return Err(format!("Cannot identify installed game: {e}")),
            };
            if ty.is_symlink() {
                if let Some(t) = metadata_target(&p, true, &mut spellings)? {
                    out.insert(p, t);
                }
            } else if ty.is_file() {
                if let Some(t) = physical_target(
                    real_dir.join(de.file_name()),
                    false,
                    &mut spellings,
                    listed_on_exfat,
                )? {
                    out.insert(p, t);
                }
            }
        }
        // A saved path may use different casing on a case-insensitive card or share.
        for n in wanted {
            if stop.load(Ordering::Relaxed) {
                return Err("Request cancelled.".into());
            }
            let p = d.join(n);
            if let Some(t) = metadata_target(&p, true, &mut spellings)? {
                out.insert(p, t);
            }
        }
    }
    if total != 0 {
        progress(total, total);
    }
    Ok(out)
}
#[derive(Hash, Eq, PartialEq)]
enum Identity {
    File(FileId),
    Member(FileId, String),
    Listing(PathBuf, String),
}
// Only strip recognised release annotations from the end of a name. A subtitle
// in brackets remains a subtitle; the complete filename stays in the local launch row.
fn release_year(s: &str) -> Option<&str> {
    (s.len() == 4
        && (s.starts_with("19") || s.starts_with("20"))
        && s.bytes().all(|b| b.is_ascii_digit()))
    .then_some(s)
}
fn technical_tag(s: &str) -> bool {
    let s = s.to_ascii_lowercase();
    let words = s
        .split([',', ';', '/', '+', ' ', '-'])
        .filter(|x| !x.is_empty())
        .collect::<Vec<_>>();
    if !words.is_empty()
        && words.iter().all(|x| {
            matches!(
                *x,
                "usa"
                    | "japan"
                    | "europe"
                    | "world"
                    | "asia"
                    | "brazil"
                    | "canada"
                    | "france"
                    | "germany"
                    | "spain"
                    | "korea"
                    | "taiwan"
                    | "netherlands"
                    | "australia"
                    | "austria"
                    | "sweden"
                    | "italy"
                    | "uk"
                    | "eur"
                    | "jap"
                    | "jpn"
                    | "us"
                    | "j"
                    | "e"
                    | "u"
                    | "en"
                    | "fr"
                    | "ja"
                    | "es"
                    | "it"
                    | "pt"
                    | "zh"
                    | "ko"
                    | "de"
                    | "nl"
                    | "sv"
                    | "fi"
                    | "da"
                    | "no"
                    | "pl"
                    | "cs"
                    | "ru"
                    | "hu"
                    | "english"
                    | "japanese"
                    | "french"
                    | "german"
                    | "england"
                    | "ocs"
                    | "ecs"
                    | "aga"
                    | "pal"
                    | "ntsc"
                    | "pd"
                    | "unl"
                    | "wip"
            )
        })
    {
        return true;
    }
    // GoodTools translation tags start with a language, e.g. [T+Eng1.0].
    // A named edition such as (T-Rex Edition) is part of the title.
    let translation = s
        .strip_prefix("t+")
        .or_else(|| s.strip_prefix("t-"))
        .is_some_and(|t| {
            let language = t
                .split(|c: char| !c.is_ascii_alphabetic())
                .next()
                .unwrap_or("");
            matches!(
                language,
                "en" | "eng"
                    | "english"
                    | "spa"
                    | "esp"
                    | "fre"
                    | "fra"
                    | "ger"
                    | "deu"
                    | "por"
                    | "ita"
                    | "bra"
                    | "chi"
                    | "chs"
                    | "cht"
                    | "jpn"
                    | "jap"
                    | "rus"
                    | "swe"
                    | "pol"
                    | "kor"
                    | "gre"
                    | "fin"
                    | "thai"
                    | "nor"
                    | "dan"
                    | "dut"
                    | "lat"
                    | "catalan"
            )
        });
    if s == "!" || translation {
        return true;
    }
    if s.len() == 4
        && (s.starts_with("19") || s.starts_with("20"))
        && s.bytes()
            .all(|b| b.is_ascii_digit() || matches!(b, b'x' | b'?'))
    {
        return true;
    }
    let digits = |v: &str| !v.is_empty() && v.bytes().all(|b| b.is_ascii_digit());
    if let Some((a, b)) = s.split_once(" of ") {
        if digits(a) && digits(b) {
            return true;
        }
    }
    let dates = s.split(['-', '.']).collect::<Vec<_>>();
    if dates.len() == 3 && dates.iter().all(|v| digits(v) && v.len() <= 4) {
        return true;
    }
    if s.as_bytes()
        .first()
        .is_some_and(|b| b"abftohpuje".contains(b))
        && s.get(1..).is_some_and(digits)
    {
        return true;
    }
    [
        "revision", "rev", "version", "ver", "v", "set", "disk", "disc", "side", "cd", "tape",
    ]
    .iter()
    .any(|pre| {
        let Some(rest) = s.strip_prefix(pre) else {
            return false;
        };
        let r = rest.trim_start_matches([' ', '.']);
        if r.len() == 1 && r.bytes().all(|b| b.is_ascii_alphabetic()) {
            return *pre != "v";
        }
        r.starts_with(|c: char| c.is_ascii_digit())
            && r.split(" of ").all(|v| {
                v.bytes().all(|b| {
                    b.is_ascii_digit() || b == b'.' || b == b'-' || (b'a'..=b'f').contains(&b)
                })
            })
    })
}
// A region and board revision in an MRA are technical metadata, not a named edition.
fn mra_board_release(tag: &str) -> bool {
    let Some((market, detail)) = tag.split_once(',') else {
        return false;
    };
    if !matches!(
        market.trim().to_ascii_lowercase().as_str(),
        "world" | "japan" | "usa" | "us" | "europe" | "asia" | "korea"
    ) {
        return false;
    }
    let mut words = detail.split_whitespace();
    let (Some(board), Some(marker), Some(revision), None) =
        (words.next(), words.next(), words.next(), words.next())
    else {
        return false;
    };
    board.bytes().all(|c| c.is_ascii_alphanumeric())
        && board.bytes().any(|c| c.is_ascii_alphabetic())
        && board.bytes().any(|c| c.is_ascii_digit())
        && matches!(
            marker.trim_end_matches('.').to_ascii_lowercase().as_str(),
            "rev" | "revision" | "ver" | "version"
        )
        && technical_tag(&format!("rev {revision}"))
}
fn compact(name: &str, mra: bool) -> (String, Option<String>, bool) {
    let mut rest = name.trim();
    let mut kept = Vec::new();
    let mut year = None;
    let mut timing_override = false;
    while let Some(close) = rest.chars().last() {
        let open = match close {
            ')' => '(',
            ']' => '[',
            _ => break,
        };
        let Some(at) = rest.rfind(open) else { break };
        let tag = &rest[at + 1..rest.len() - 1];
        if tag.contains(['[', ']', '(', ')']) {
            break;
        }
        if let Some(y) = release_year(tag) {
            year = Some(y.to_owned());
        } else if mra && matches!(tag.trim().to_ascii_lowercase().as_str(), "240p" | "480i") {
            timing_override = true;
        } else if !(technical_tag(tag) || mra && mra_board_release(tag)) {
            kept.push(&rest[at..]);
        }
        rest = rest[..at].trim_end();
    }
    let label = std::iter::once(rest)
        .chain(kept.into_iter().rev())
        .filter(|v| !v.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    (
        if label.is_empty() {
            name.to_owned()
        } else {
            label
        },
        year,
        timing_override,
    )
}
fn build(
    c: &Catalogue,
    stop: &AtomicBool,
    progress: &mut impl FnMut(usize, usize),
) -> Result<Platforms> {
    let paths = c
        .entries
        .iter()
        .filter_map(|e| match &e.row.kind {
            Kind::Play(Launch::File(p)) => Some(
                crate::zip::split_member_path(p)
                    .map(|(a, _)| a)
                    .unwrap_or_else(|| p.clone()),
            ),
            _ => None,
        })
        .collect();
    let targets = resolve(paths, stop, progress)?;
    // Multiple names/locations for the same physical target share one discovery row.
    // Prefer the real file over an organiser link for artwork and launch.
    type LaunchRows = Vec<(usize, String, bool)>;
    let mut objects: HashMap<(&str, Identity), LaunchRows> = HashMap::new();
    for (i, e) in c.entries.iter().enumerate() {
        if stop.load(Ordering::Relaxed) {
            return Err("Request cancelled.".into());
        }
        let (ident, title, link) = match &e.row.kind {
            Kind::Play(Launch::File(p)) => {
                if let Some((a, m)) = crate::zip::split_member_path(p) {
                    let Some(t) = targets.get(&a) else { continue };
                    let name = stem(Path::new(&m));
                    (Identity::Member(t.id.clone(), m), name, t.link)
                } else {
                    let Some(t) = targets.get(p) else { continue };
                    (Identity::File(t.id.clone()), t.stem.clone(), t.link)
                }
            }
            Kind::Play(Launch::AmigaVision { install, title }) => (
                Identity::Listing(install.clone(), title.clone()),
                public_title(title),
                false,
            ),
            _ => continue,
        };
        let title = public_title(&title);
        if !title.is_empty() {
            objects
                .entry((&e.system, ident))
                .or_default()
                .push((i, title, link));
        }
    }
    drop(targets);
    struct Copies {
        mra: bool,
        mra_priority: (bool, bool, bool),
        label: String,
        disk: String,
        year: Option<String>,
        ids: Vec<usize>,
    }
    let mut grouped: BTreeMap<(String, String), Vec<Copies>> = BTreeMap::new();
    for ((system, _), mut entries) in objects {
        entries.sort_by(|a, b| (a.2, &a.1, a.0).cmp(&(b.2, &b.1, b.0)));
        let (i, filename, alias) = &entries[0];
        let row = &c.entries[*i];
        let indexed = public_game_title(row.guide_title(), &row.row.kind);
        let file = match &row.row.kind {
            Kind::Play(Launch::File(p)) => p.file_name().and_then(OsStr::to_str),
            _ => None,
        };
        let title = if *alias
            || indexed.is_empty()
            || file.is_some_and(|f| f.eq_ignore_ascii_case(&indexed))
        {
            filename
        } else {
            &indexed
        };
        // Discovery lists games, not dump revisions. Keep every local launch index below.
        let mra = matches!(&row.row.kind,Kind::Play(Launch::File(p)) if p.extension().is_some_and(|e|e.eq_ignore_ascii_case("mra")));
        let alternative = mra
            && matches!(&row.row.kind,Kind::Play(Launch::File(p)) if p.components().any(|c|c.as_os_str().eq_ignore_ascii_case("_alternatives")));
        let (label, y, timing) = compact(title, mra);
        let (disk, dy, file_timing) = compact(filename, mra);
        grouped
            .entry((public_title(system), label.to_lowercase()))
            .or_default()
            .push(Copies {
                mra,
                mra_priority: (timing || file_timing, mra && *alias, alternative),
                label,
                disk,
                year: y.or(dy),
                ids: entries.into_iter().map(|v| v.0).collect(),
            });
    }
    // Keep the actual indexed names first; allocate alternate names after all primaries are known.
    type Alternates = BTreeMap<(String, String), (String, Vec<usize>)>;
    let mut alternates: BTreeMap<String, Alternates> = BTreeMap::new();
    let mut result = Platforms::new();
    for ((system, _), mut rows) in grouped {
        rows.sort_by(|a, b| {
            (a.mra_priority, &a.label, &a.disk, &a.year, &a.ids).cmp(&(
                b.mra_priority,
                &b.label,
                &b.disk,
                &b.year,
                &b.ids,
            ))
        });
        let different = rows
            .iter()
            .map(|r| r.disk.to_lowercase())
            .collect::<HashSet<_>>()
            .len()
            > 1;
        let years = rows
            .iter()
            .filter_map(|r| r.year.as_ref())
            .collect::<HashSet<_>>()
            .len()
            > 1;
        let base = rows[0].label.clone();
        // Even without a single unambiguous launch, an indexed title is not
        // available to another game's generated filename.
        result
            .entry(system.clone())
            .or_default()
            .entry(base.clone())
            .or_default();
        // Several MRA filenames can share one real indexed game name. Keep that name
        // on its normal launch, and use the other actual filenames as alternate titles.
        // Different dated games with the same title still need their disambiguators.
        let arcade_anchor = (different && !years && rows.iter().all(|r| r.mra)).then(|| {
            rows.iter()
                // Prefer normal timing, but keep an exact regional market
                // name even when its standard-timing MRA is in _alternatives.
                .take_while(|r| r.mra_priority.0 == rows[0].mra_priority.0)
                .find(|r| r.disk.eq_ignore_ascii_case(&base))
                .unwrap_or(&rows[0])
                .disk
                .clone()
        });
        for row in rows {
            let mut label = if let Some(anchor) = &arcade_anchor {
                if row.disk.eq_ignore_ascii_case(anchor) {
                    base.clone()
                } else {
                    row.disk
                }
            } else if different && !row.disk.eq_ignore_ascii_case(&base) {
                if row.disk.to_lowercase().contains(&base.to_lowercase()) {
                    row.disk
                } else {
                    format!("{base} ({})", row.disk)
                }
            } else {
                base.clone()
            };
            if years {
                if let Some(y) = row.year {
                    label.push_str(&format!(" ({y})"));
                }
            }
            if !label.eq_ignore_ascii_case(&base) {
                alternates
                    .entry(system.clone())
                    .or_default()
                    .entry((base.clone(), label.to_lowercase()))
                    .or_insert_with(|| (label, Vec::new()))
                    .1
                    .extend(row.ids);
                continue;
            }
            result
                .entry(system.clone())
                .or_default()
                .entry(label)
                .or_default()
                .extend(row.ids);
        }
    }
    for (system, other) in alternates {
        let titles = result.entry(system).or_default();
        let mut occupied: HashSet<String> = titles.keys().map(|n| n.to_lowercase()).collect();
        titles.retain(|_, ids| !ids.is_empty());
        let other: Vec<_> = other.into_iter().collect();
        let mut by_name: HashMap<&str, Vec<usize>> = HashMap::new();
        for (i, ((_, key), _)) in other.iter().enumerate() {
            by_name.entry(key).or_default().push(i);
        }
        // A generated qualifier can itself be a real filename. Propagate those collisions
        // before assigning any bare alternate, so iteration order can't change its launch.
        let mut qualify = vec![false; other.len()];
        let mut queue = Vec::new();
        for (key, indices) in &by_name {
            if indices.len() > 1 || occupied.contains(*key) {
                for &i in indices {
                    qualify[i] = true;
                    queue.push(i);
                }
            }
        }
        while let Some(i) = queue.pop() {
            let ((owner, _), (disk, _)) = &other[i];
            if let Some(indices) =
                by_name.remove(format!("{owner} ({disk})").to_lowercase().as_str())
            {
                for j in indices {
                    if !qualify[j] {
                        qualify[j] = true;
                        queue.push(j);
                    }
                }
            }
        }
        drop(by_name);
        for (i, ((_, key), _)) in other.iter().enumerate() {
            if !qualify[i] {
                occupied.insert(key.clone());
            }
        }
        for (i, ((owner, _), (disk, ids))) in other.into_iter().enumerate() {
            let label = if !qualify[i] {
                disk
            } else {
                let qualified = format!("{owner} ({disk})");
                let mut name = qualified.clone();
                let mut occurrence = 2;
                // A real primary title takes precedence even over a generated qualifier.
                while !occupied.insert(name.to_lowercase()) {
                    name = format!("{qualified} [{occurrence}]");
                    occurrence += 1;
                }
                name
            };
            titles.insert(label, ids);
        }
    }
    Ok(result)
}
