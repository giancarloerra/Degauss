//! A written-down copy of what the card holds.
//!
//! Reading a system means listing every folder under it and parsing its
//! `gamelist.xml`. On this hardware that is seconds for a large system, and
//! a walk of every system to find the ones holding nothing takes far longer
//! than a cold start should. None of it changes between one run and the
//! next unless the card does, and the card changes when somebody changes
//! it, not while a frontend is running.
//!
//! So it is written down once and read back afterwards. Deliberately NOT
//! rebuilt on its own: a frontend that decides for itself when to spend
//! twenty seconds is a frontend that stops for twenty seconds at a moment
//! of its own choosing. Rebuilding is a menu entry.
//!
//! One file per system, plus a small index. Startup reads only the index,
//! which is what makes it cheap; a system's own file is read when that
//! system is opened.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard};

use serde::{Deserialize, Serialize};

use crate::browse::{Kind, Launch, Library, Place, Row, MAX_DEPTH};
use crate::error::{DegaussError, Result};

/// Bumped when the shape of what is written changes, so an old file is
/// ignored rather than misread.
const FORMAT: u32 = 1;
const ARTWORK_PACK_FORMAT: u32 = 3;
const CORE_GAME_MAP_FORMAT: u32 = 1;
static CORE_GAME_MAP_WRITE: Mutex<()> = Mutex::new(());

/// What is known about every system, small enough to read at startup.
#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct Index {
    pub format: u32,
    /// Keyed by the system's id from the table.
    pub systems: BTreeMap<String, Summary>,
}

/// What one system holds.
#[derive(Serialize, Deserialize, Default, Debug, Clone, Copy, PartialEq, Eq)]
pub struct Summary {
    pub games: usize,
    pub folders: usize,
}

/// Every folder of one system, as it was when this was written.
#[derive(Serialize, Deserialize, Default, Debug, Clone)]
pub struct SystemCache {
    pub format: u32,
    /// Keyed by [`Place::key`].
    pub folders: BTreeMap<String, Folder>,
}

/// Canonical Arcade descriptors grouped by the core they load.
///
/// This is independent of the selected metadata source: both Gamelist and
/// Artwork Pack caches contain the same launch paths. It is kept beside those
/// caches so Core Updates never has to open thousands of MRA files itself.
#[derive(Serialize, Deserialize, Default, Debug, Clone, PartialEq, Eq)]
pub struct CoreGameMap {
    format: u32,
    by_identity: BTreeMap<String, Vec<PathBuf>>,
}

impl CoreGameMap {
    pub fn paths(&self, identity: &str) -> &[PathBuf] {
        self.by_identity
            .get(identity)
            .map(Vec::as_slice)
            .unwrap_or_default()
    }
}

/// Independent envelope for source-neutral rows. Keeping it under its own
/// path and version prevents a Pack selection from changing or invalidating
/// the released gamelist cache format.
#[derive(Serialize, Deserialize, Debug, Clone)]
struct ArtworkPackCache {
    format: u32,
    cache: SystemCache,
    fingerprints: ContentFingerprints,
    /// True only when the cancellable Pack worker inspected every row in
    /// this source-neutral cache. Ordinary legacy rebuilds can preserve valid
    /// fingerprints, but cannot claim that newly added rows were covered.
    fingerprints_complete: bool,
}

pub type ContentFingerprints = BTreeMap<String, ContentFingerprint>;

#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
pub struct ContentFingerprint {
    pub size: u64,
    pub modified_seconds: u64,
    pub modified_nanos: u32,
    pub crc32: u32,
}

impl ContentFingerprint {
    /// A persisted CRC is valid only for the exact file snapshot that was
    /// hashed. The provider worker obtains this metadata while validating a
    /// complete cache before the snapshot reaches browse projection.
    pub fn matches_metadata(self, metadata: &std::fs::Metadata) -> bool {
        let Some(modified) = metadata
            .modified()
            .ok()
            .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
        else {
            return false;
        };
        metadata.is_file()
            && metadata.len() == self.size
            && modified.as_secs() == self.modified_seconds
            && modified.subsec_nanos() == self.modified_nanos
    }
}

#[derive(Debug, Clone)]
pub struct ArtworkPackData {
    pub cache: SystemCache,
    pub fingerprints: ContentFingerprints,
    pub fingerprints_complete: bool,
}

#[derive(Debug, Clone)]
pub struct StagedSystemCache {
    pub id: String,
    pub cache: SystemCache,
    pub fingerprints: ContentFingerprints,
    pub fingerprints_complete: bool,
}

/// One folder's listing.
#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct Folder {
    /// When the folder itself last changed, seconds since the epoch.
    ///
    /// Kept so a rebuild can skip what has not moved. Not consulted while
    /// browsing: see the note at the top of this file.
    pub mtime: i64,
    pub rows: Vec<Row>,
    /// Playable things below this folder, at any depth.
    pub games: usize,
}

impl Default for Index {
    fn default() -> Self {
        Self::new()
    }
}

impl Index {
    pub fn new() -> Index {
        Index {
            format: FORMAT,
            systems: BTreeMap::new(),
        }
    }
}

impl SystemCache {
    pub(crate) fn without_support_files(mut self, config: &crate::config::SystemConfig) -> Self {
        if config.is_pasopia7() || config.is_ngage() {
            let mut lost = BTreeMap::new();
            for (key, folder) in &mut self.folders {
                let before = folder.rows.len();
                config.remove_cached_support_files(&mut folder.rows);
                let count = before - folder.rows.len();
                if count > 0 {
                    folder.games = folder.games.saturating_sub(count);
                    lost.insert(key.clone(), count);
                }
            }
            // Update the affected ancestors' existing bottom-up counts, without a disk scan.
            for _ in 0..self.folders.len() {
                if lost.is_empty() {
                    break;
                }
                let mut parents = BTreeMap::new();
                for (key, folder) in &mut self.folders {
                    let mut total = 0usize;
                    for row in &mut folder.rows {
                        if let Kind::Enter(place) = &row.kind {
                            if let Some(n) = lost.get(&place.key()) {
                                row.below = row.below.map(|v| v.saturating_sub(*n));
                                total = total.saturating_add(*n);
                            }
                        }
                    }
                    if total > 0 {
                        folder.games = folder.games.saturating_sub(total);
                        parents.insert(key.clone(), total);
                    }
                }
                lost = parents;
            }
        }
        self
    }
    pub fn get(&self, place: &Place) -> Option<&Folder> {
        self.folders.get(&place.key())
    }

    /// What this system holds, taken from the folder it starts in rather
    /// than by adding every folder up: the counts already run bottom-up, so
    /// the top one is the total.
    pub fn summary(&self, start: &Place) -> Summary {
        Summary {
            games: self.get(start).map(|folder| folder.games).unwrap_or(0),
            folders: self.folders.len(),
        }
    }

    /// Where the browser should enter an already indexed system.
    ///
    /// A configured multi-root system keeps [`Place::Roots`] in its cache so
    /// its complete count and every real location remain represented. The
    /// chooser itself is useful only when at least two roots contribute
    /// playable content. The bottom-up counts already written on its rows
    /// answer that without touching the card again.
    pub fn navigation_start(&self, configured: &Place) -> Place {
        if configured != &Place::Roots {
            return configured.clone();
        }
        let Some(roots) = self.get(configured) else {
            return Place::Roots;
        };
        let mut contributing = None;
        for row in &roots.rows {
            let Some(below) = row.below else {
                // A cache that cannot prove a root empty keeps the chooser.
                return Place::Roots;
            };
            if below == 0 {
                continue;
            }
            let Kind::Enter(place) = &row.kind else {
                // Root listings contain folders. Preserve the established
                // screen if a future cache contains another row shape.
                return Place::Roots;
            };
            if contributing.is_some() {
                return Place::Roots;
            }
            contributing = Some(place.clone());
        }
        contributing.unwrap_or(Place::Roots)
    }
}

/// Where the cache lives: beside the settings, on the card, so it survives
/// a power cycle. That is the whole point of it.
pub fn dir_for(settings_path: &Path) -> PathBuf {
    settings_path
        .parent()
        .unwrap_or(Path::new("."))
        .join("cache")
}

pub fn index_path(dir: &Path) -> PathBuf {
    dir.join("index.bin")
}

pub fn core_catalogue_path(dir: &Path) -> PathBuf {
    dir.join("cores.bin")
}

pub fn core_game_map_path(dir: &Path) -> PathBuf {
    dir.join("core-games.bin")
}

/// A system's own file. The id comes from the shipped systems table and is
/// plain, but it decides a filename, so anything surprising is replaced
/// rather than trusted.
pub fn system_path(dir: &Path, id: &str) -> PathBuf {
    let safe: String = id
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect();
    dir.join(format!("{safe}.bin"))
}

pub fn artwork_pack_system_path(dir: &Path, id: &str) -> PathBuf {
    system_path(&dir.join("artwork-pack"), id)
}

pub fn load_index(dir: &Path) -> Option<Index> {
    let bytes = std::fs::read(index_path(dir)).ok()?;
    let index: Index = postcard::from_bytes(&bytes).ok()?;
    (index.format == FORMAT).then_some(index)
}

pub fn load_core_catalogue(dir: &Path) -> Option<crate::systems::CoreCatalogue> {
    let bytes = std::fs::read(core_catalogue_path(dir)).ok()?;
    let catalogue: crate::systems::CoreCatalogue = postcard::from_bytes(&bytes).ok()?;
    (catalogue.format == crate::systems::CoreCatalogue::FORMAT).then_some(catalogue)
}

pub fn load_core_game_map(dir: &Path) -> Option<CoreGameMap> {
    let bytes = std::fs::read(core_game_map_path(dir)).ok()?;
    let map: CoreGameMap = postcard::from_bytes(&bytes).ok()?;
    (map.format == CORE_GAME_MAP_FORMAT).then_some(map)
}

pub fn load_system(dir: &Path, id: &str) -> Option<SystemCache> {
    load_system_checked(dir, id).ok().flatten()
}

#[cfg(test)]
thread_local! {
    pub(crate) static SYSTEM_CACHE_READS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// Read a system cache without reducing storage or current-format damage to
/// an ordinary missing cache. Browsing retains the established optional
/// wrapper above; background features use this form so their log keeps the
/// failing layer visible.
pub fn load_system_checked(dir: &Path, id: &str) -> Result<Option<SystemCache>> {
    #[cfg(test)]
    SYSTEM_CACHE_READS.set(SYSTEM_CACHE_READS.get() + 1);
    let path = system_path(dir, id);
    let bytes = match std::fs::read(&path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(DegaussError::io("reading the system cache", &path, error)),
    };
    let cache: SystemCache = postcard::from_bytes(&bytes)
        .map_err(|error| DegaussError::malformed("system cache", &path, error.to_string()))?;
    Ok((cache.format == FORMAT).then_some(cache))
}

pub fn load_artwork_pack_system(dir: &Path, id: &str) -> Option<SystemCache> {
    load_artwork_pack_data(dir, id).map(|data| data.cache)
}

pub fn load_artwork_pack_data(dir: &Path, id: &str) -> Option<ArtworkPackData> {
    load_artwork_pack_data_checked(dir, id).ok().flatten()
}

/// The same, telling a cache that is not there from one that cannot be
/// read: where the answer decides whether a complete result exists to be
/// kept, a file that cannot be read at that moment is not a missing one.
/// A file that does not decode is no cache, as it is for every cache.
pub fn load_artwork_pack_data_checked(dir: &Path, id: &str) -> Result<Option<ArtworkPackData>> {
    Ok(read_artwork_pack_cache(dir, id)?.map(|(_, data)| data))
}

/// The same, with the cache's marker: CRC32 of the file's bytes as read,
/// the revision a prepared mapping was made against. A replaced file,
/// whoever wrote it, is a different marker, and a mapping prepared
/// against the old one says so. Hashed only here, for the readers that
/// compare or write the marker down; every other reader decodes alone.
pub fn load_artwork_pack_data_marked(
    dir: &Path,
    id: &str,
) -> Result<Option<(ArtworkPackData, u32)>> {
    Ok(read_artwork_pack_cache(dir, id)?.map(|(bytes, data)| (data, crc32fast::hash(&bytes))))
}

fn read_artwork_pack_cache(dir: &Path, id: &str) -> Result<Option<(Vec<u8>, ArtworkPackData)>> {
    let path = artwork_pack_system_path(dir, id);
    let bytes = match std::fs::read(&path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => {
            return Err(DegaussError::io(
                "reading the Artwork Pack cache",
                &path,
                error,
            ))
        }
    };
    let Ok(cache) = postcard::from_bytes::<ArtworkPackCache>(&bytes) else {
        return Ok(None);
    };
    if cache.format != ARTWORK_PACK_FORMAT || cache.cache.format != FORMAT {
        return Ok(None);
    }
    let data = ArtworkPackData {
        cache: cache.cache,
        fingerprints: cache.fingerprints,
        fingerprints_complete: cache.fingerprints_complete,
    };
    Ok(Some((bytes, data)))
}

pub(crate) fn write(path: &Path, bytes: &[u8]) -> Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| DegaussError::io("making the cache folder", parent, e))?;
    }
    // Written beside and moved into place: a half-written cache that is
    // read back as if it were whole is worse than none at all.
    let temp = path.with_extension("part");
    std::fs::write(&temp, bytes).map_err(|e| DegaussError::io("writing the cache", &temp, e))?;
    if std::fs::rename(&temp, path).is_ok() {
        return Ok(());
    }
    // The card is exFAT and has been seen to refuse the move even with
    // both names in the same folder. Writing straight to the name is the
    // fallback: less safe against an interrupted write, but a file cut
    // short fails to decode and is read as no cache rather than as a
    // wrong one, which is the same outcome as not having written it.
    let outcome =
        std::fs::write(path, bytes).map_err(|e| DegaussError::io("writing the cache", path, e));
    let _ = std::fs::remove_file(&temp);
    outcome
}

pub fn save_index(dir: &Path, index: &Index) -> Result<()> {
    let bytes = postcard::to_stdvec(index)
        .map_err(|e| DegaussError::unsupported("cache", format!("writing the index: {e}")))?;
    write(&index_path(dir), &bytes)
}

pub fn save_core_catalogue(dir: &Path, catalogue: &crate::systems::CoreCatalogue) -> Result<()> {
    let bytes = postcard::to_allocvec(catalogue).map_err(|error| {
        DegaussError::unsupported("encoding the core catalogue", error.to_string())
    })?;
    write(&core_catalogue_path(dir), &bytes)
}

#[cfg(test)]
pub fn save_system(dir: &Path, id: &str, cache: &SystemCache) -> Result<()> {
    let bytes = postcard::to_stdvec(cache)
        .map_err(|e| DegaussError::unsupported("cache", format!("writing {id}: {e}")))?;
    write(&system_path(dir, id), &bytes)
}

/// Read one whole system off the card and write down what is there.
///
/// Every folder is listed unfiltered, so what is written is the card as it
/// is and the settings decide what is shown afterwards. The count of
/// playable things under each folder is worked out on the way back up, so
/// the answer to "is there anything in here" costs a lookup rather than a
/// walk.
///
/// An archive that cannot be read, or a member of one that Main cannot use,
/// is left out and written to `warnings` with its reason: the rest of the
/// system is still written down. A folder that cannot be read is still an
/// error, because nothing says how much of the system sat under it.
pub fn build_system_checked(library: &Library, warnings: &mut Vec<String>) -> Result<SystemCache> {
    build_system_controlled(library, &AtomicBool::new(false), warnings, &mut |_, _| {})?
        .ok_or_else(|| DegaussError::unsupported("cache build", "cancelled"))
}

#[cfg(test)]
pub fn build_system(library: &Library) -> SystemCache {
    build_system_checked(library, &mut Vec::new()).expect("fixture cache must build")
}

/// Build with cooperative cancellation and progress between filesystem
/// places. The callback receives completed folders and discovered games.
pub fn build_system_controlled(
    library: &Library,
    cancelled: &AtomicBool,
    warnings: &mut Vec<String>,
    progress: &mut impl FnMut(usize, usize),
) -> Result<Option<SystemCache>> {
    build_system_observed(
        library,
        cancelled,
        warnings,
        &mut |_, folders, games, starting| {
            if !starting {
                progress(folders, games);
            }
        },
    )
}

pub fn build_system_observed(
    library: &Library,
    cancelled: &AtomicBool,
    warnings: &mut Vec<String>,
    progress: &mut impl FnMut(&Place, usize, usize, bool),
) -> Result<Option<SystemCache>> {
    let mut cache = SystemCache {
        format: FORMAT,
        folders: BTreeMap::new(),
    };
    let mut seen = Vec::new();
    let mut folders = 0usize;
    let mut games = 0usize;
    let completed = walk_controlled(
        library,
        &library.start(),
        0,
        &mut cache,
        &mut seen,
        cancelled,
        warnings,
        &mut folders,
        &mut games,
        progress,
    )?;
    Ok(completed.map(|_| cache))
}

/// The reason an archive is skipped whole, when the error is the archive
/// reader's own: its directory could not be read or does not hold together.
/// The archive is named once by the caller; its own error would name it
/// again, and the summary has to fit a screen.
fn archive_skip_reason(error: &DegaussError, place: &Place) -> Option<String> {
    let Place::Archive(archive) = place else {
        return None;
    };
    match error {
        DegaussError::Malformed { what, path, detail } if path == archive => {
            Some(format!("{what} is malformed: {detail}"))
        }
        DegaussError::Io { what, path, source } if path == archive => {
            Some(format!("{what} failed: {source}"))
        }
        _ => None,
    }
}

/// The one playable row written while walking a subtree, when there really
/// is only one. Folder rows do not duplicate their descendants, so exactly
/// one game below an archive produces exactly one playable cached row here.
fn sole_written_game(cache: &SystemCache, keys: &[String]) -> Option<Row> {
    let mut found = None;
    for row in keys
        .iter()
        .filter_map(|key| cache.folders.get(key))
        .flat_map(|folder| folder.rows.iter())
    {
        if matches!(row.kind, Kind::Play(_)) {
            if found.is_some() {
                return None;
            }
            found = Some(row.clone());
        }
    }
    found
}

#[allow(clippy::too_many_arguments)]
fn walk_controlled(
    library: &Library,
    place: &Place,
    depth: usize,
    cache: &mut SystemCache,
    seen: &mut Vec<String>,
    cancelled: &AtomicBool,
    warnings: &mut Vec<String>,
    folders_done: &mut usize,
    games_done: &mut usize,
    progress: &mut impl FnMut(&Place, usize, usize, bool),
) -> Result<Option<usize>> {
    if cancelled.load(Ordering::Relaxed) {
        return Ok(None);
    }
    let key = place.key();
    if depth > MAX_DEPTH {
        return Err(DegaussError::unsupported(
            "cache traversal",
            format!(
                "{} exceeds the maximum folder depth of {MAX_DEPTH}",
                place.path().display()
            ),
        ));
    }
    if seen.contains(&key) {
        return Ok(Some(0));
    }
    seen.push(key.clone());
    progress(place, *folders_done, *games_done, true);
    if cancelled.load(Ordering::Relaxed) {
        return Ok(None);
    }
    let (mut rows, _, skipped) = library.list_reporting(place, true)?;
    if !skipped.is_empty() {
        // The listing wrote every member to the log with its reason when it
        // read the archive. The summary on screen gets one line per reason,
        // with a count, so it stays readable for an archive with hundreds
        // of them.
        let mut reasons = BTreeMap::new();
        for skipped in skipped {
            *reasons.entry(skipped.reason).or_insert(0usize) += 1;
        }
        for (reason, count) in reasons {
            warnings.push(format!(
                "{}: {count} member{} skipped: {reason}",
                place.path().display(),
                if count == 1 { "" } else { "s" }
            ));
        }
    }

    let mut games = 0;
    let mut dropped = Vec::new();
    for (index, row) in rows.iter_mut().enumerate() {
        if cancelled.load(Ordering::Relaxed) {
            return Ok(None);
        }
        omit_non_utf8_cover(row);
        match &row.kind {
            Kind::Up => dropped.push(index),
            Kind::Play(_) => {
                games += 1;
                *games_done += 1;
            }
            Kind::Enter(inner) => {
                // `Place::Roots` is a synthetic chooser, not a directory
                // below a configured game root. Crossing it therefore does
                // not consume one of the depth levels direct browsing uses.
                let next_depth = if matches!(place, Place::Roots) {
                    depth
                } else {
                    depth + 1
                };
                if let Place::ArchiveDirectory { archive, prefix } = inner {
                    if next_depth > MAX_DEPTH {
                        // A folder inside an archive that would sit past
                        // the depth the walk goes is that folder's
                        // condition, not the archive's and not the
                        // system's: its row goes and nothing under it is
                        // written down, the warning names the archive and
                        // the folder, and the archive's other members stay.
                        // A folder on the card that deep is the system's
                        // failure it has always been.
                        let line = format!(
                            "{}/{prefix}: skipped: {}",
                            archive.display(),
                            crate::browse::member_depth_reason()
                        );
                        crate::note(&format!("zip          {line}"));
                        warnings.push(line);
                        dropped.push(index);
                        continue;
                    }
                }
                let before = (seen.len(), *folders_done, *games_done, warnings.len());
                let below = match walk_controlled(
                    library,
                    &inner.clone(),
                    next_depth,
                    cache,
                    seen,
                    cancelled,
                    warnings,
                    folders_done,
                    games_done,
                    progress,
                ) {
                    Ok(Some(below)) => below,
                    Ok(None) => return Ok(None),
                    Err(error) => {
                        // An archive whose directory does not hold together
                        // is left out whole: every folder its subtree already
                        // wrote is taken back (its keys were pushed to `seen`
                        // before being written), the progress counts it
                        // raised and the member lines its listing added to
                        // the summary go back with it, its row goes, and the
                        // rest of the system carries on. Nothing of it is
                        // ever published half done. Any other failure under
                        // it is the system's as before.
                        let Some(reason) = archive_skip_reason(&error, inner) else {
                            return Err(error);
                        };
                        // The log gets the whole error here, whatever later
                        // becomes of the summary this scan is building.
                        crate::note(&format!(
                            "zip          {}: skipped: {error}",
                            inner.path().display()
                        ));
                        for key in seen.drain(before.0..) {
                            cache.folders.remove(&key);
                        }
                        *folders_done = before.1;
                        *games_done = before.2;
                        warnings.truncate(before.3);
                        warnings.push(format!("{}: skipped: {reason}", inner.path().display()));
                        dropped.push(index);
                        continue;
                    }
                };
                if matches!(inner, Place::Archive(_)) && below == 1 {
                    let sole = sole_written_game(cache, &seen[before.0..]).ok_or_else(|| {
                        DegaussError::unsupported(
                            "cache traversal",
                            format!(
                                "{} contains one game but no sole playable row was written",
                                inner.path().display()
                            ),
                        )
                    })?;
                    let Kind::Play(Launch::File(target)) = &sole.kind else {
                        return Err(DegaussError::unsupported(
                            "cache traversal",
                            format!(
                                "{} contains one game with an unsupported archive target",
                                inner.path().display()
                            ),
                        ));
                    };
                    let sole = library.flattened_archive_row(target);
                    // The member now lives in its containing folder. Remove
                    // the virtual archive places so cache folder counts and
                    // future navigation describe only reachable screens.
                    for key in seen.drain(before.0..) {
                        cache.folders.remove(&key);
                    }
                    *row = sole;
                } else {
                    row.below = Some(below);
                }
                games += below;
            }
        }
    }
    if !dropped.is_empty() {
        // `dropped` was filled in row order, so one cursor over it meets
        // each dropped row as `retain` reaches it.
        let mut next = dropped.iter().copied().peekable();
        let mut index = 0;
        rows.retain(|_| {
            let drop = next.next_if_eq(&index).is_some();
            index += 1;
            !drop
        });
    }
    cache.folders.insert(
        key,
        Folder {
            mtime: mtime_of(place.path()),
            rows,
            games,
        },
    );
    *folders_done += 1;
    progress(place, *folders_done, *games_done, false);
    if cancelled.load(Ordering::Relaxed) {
        return Ok(None);
    }
    Ok(Some(games))
}

fn omit_non_utf8_cover(row: &mut Row) {
    if row
        .cover
        .as_ref()
        .is_some_and(|path| path.to_str().is_none())
    {
        if let Some(path) = row.cover.take() {
            crate::note(&format!(
                "artwork path {path:?}: skipped: path is not UTF-8"
            ));
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CacheKind {
    Gamelist,
    ArtworkPack,
}

fn encode_for(kind: CacheKind, staged: &StagedSystemCache) -> Result<Vec<u8>> {
    let id = &staged.id;
    match kind {
        CacheKind::Gamelist => postcard::to_stdvec(&staged.cache)
            .map_err(|error| DegaussError::unsupported("cache", format!("writing {id}: {error}"))),
        CacheKind::ArtworkPack => postcard::to_stdvec(&ArtworkPackCache {
            format: ARTWORK_PACK_FORMAT,
            cache: staged.cache.clone(),
            fingerprints: staged.fingerprints.clone(),
            fingerprints_complete: staged.fingerprints_complete,
        })
        .map_err(|error| {
            DegaussError::unsupported("artwork pack cache", format!("writing {id}: {error}"))
        }),
    }
}

fn path_for_kind(dir: &Path, kind: CacheKind, id: &str) -> PathBuf {
    match kind {
        CacheKind::Gamelist => system_path(dir, id),
        CacheKind::ArtworkPack => artwork_pack_system_path(dir, id),
    }
}

fn validate_encoded(kind: CacheKind, bytes: &[u8]) -> bool {
    match kind {
        CacheKind::Gamelist => {
            postcard::from_bytes::<SystemCache>(bytes).is_ok_and(|cache| cache.format == FORMAT)
        }
        CacheKind::ArtworkPack => postcard::from_bytes::<ArtworkPackCache>(bytes)
            .is_ok_and(|cache| cache.format == ARTWORK_PACK_FORMAT && cache.cache.format == FORMAT),
    }
}

/// Read only canonical top-level Arcade descriptors already represented by a
/// completed Arcade cache. Organised and alternative subfolders may contain
/// many links to the same game; they must not turn one core into an arbitrary
/// many-game match.
fn build_core_game_map(cache: &SystemCache, cancelled: &AtomicBool) -> Option<CoreGameMap> {
    build_core_game_map_observed(cache, cancelled, &mut |_| {}, None)
}

fn build_core_game_map_observed(
    cache: &SystemCache,
    cancelled: &AtomicBool,
    progress: &mut dyn FnMut(usize),
    mut rom_check: Option<(
        &mut crate::arcade_roms::Lookup,
        &mut crate::arcade_roms::Missing,
    )>,
) -> Option<CoreGameMap> {
    let mut by_identity = BTreeMap::<String, Vec<PathBuf>>::new();
    let mut checked = 0;
    progress(checked);
    for row in cache.folders.values().flat_map(|folder| folder.rows.iter()) {
        if cancelled.load(Ordering::Relaxed) {
            return None;
        }
        let Kind::Play(Launch::File(path)) = &row.kind else {
            continue;
        };
        let canonical = path
            .extension()
            .and_then(|extension| extension.to_str())
            .is_some_and(|extension| extension.eq_ignore_ascii_case("mra"))
            && path
                .parent()
                .and_then(Path::file_name)
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.eq_ignore_ascii_case("_Arcade"));
        if !canonical {
            continue;
        }
        checked += 1;
        if checked % 32 == 0 {
            progress(checked);
        }
        let what = "Arcade core artwork mapping";
        let Ok(text) = crate::favorites::read_mgl_text(path, what) else {
            continue;
        };
        if let Some((lookup, missing)) = &mut rom_check {
            if lookup.missing(path, &text) {
                missing.insert(path.clone());
            }
        }
        let Ok(descriptor) = crate::favorites::descriptor_reference_text(path, what, &text) else {
            continue;
        };
        let Some(stem) = descriptor
            .rbf
            .as_deref()
            .and_then(|rbf| Path::new(rbf.trim()).file_stem())
            .and_then(|stem| stem.to_str())
        else {
            continue;
        };
        let identity = crate::systems::core_name(stem);
        if !identity.is_empty() {
            by_identity.entry(identity).or_default().push(path.clone());
        }
    }
    if checked % 32 != 0 {
        progress(checked);
    }
    for paths in by_identity.values_mut() {
        paths.sort();
        paths.dedup();
    }
    Some(CoreGameMap {
        format: CORE_GAME_MAP_FORMAT,
        by_identity,
    })
}

/// Restore the small Arcade core-to-game lookup introduced after the main
/// system-cache format. Existing installations can therefore use Core
/// Updates artwork without rebuilding their library. The one-time descriptor
/// reads stay in the caller's cancellable worker; subsequent selections read
/// only this sidecar.
pub fn ensure_core_game_map(
    dir: &Path,
    arcade_cache: &SystemCache,
    cancelled: &AtomicBool,
) -> Result<Option<CoreGameMap>> {
    if let Some(map) = load_core_game_map(dir) {
        return Ok(Some(map));
    }
    if cancelled.load(Ordering::Relaxed) {
        return Ok(None);
    }
    let Some(map) = build_core_game_map(arcade_cache, cancelled) else {
        return Ok(None);
    };
    if cancelled.load(Ordering::Relaxed) {
        return Ok(None);
    }
    save_core_game_map_if_missing(dir, &map).map(Some)
}

fn lock_core_game_map_writer() -> Result<MutexGuard<'static, ()>> {
    CORE_GAME_MAP_WRITE.lock().map_err(|_| {
        DegaussError::unsupported("core game map", "the cache writer lock was poisoned")
    })
}

fn save_core_game_map_if_missing(dir: &Path, map: &CoreGameMap) -> Result<CoreGameMap> {
    let _writer = lock_core_game_map_writer()?;
    if let Some(saved) = load_core_game_map(dir) {
        return Ok(saved);
    }
    let bytes = postcard::to_stdvec(map).map_err(|error| {
        DegaussError::unsupported("core game map", format!("writing the map: {error}"))
    })?;
    write(&core_game_map_path(dir), &bytes)?;
    load_core_game_map(dir).ok_or_else(|| {
        DegaussError::unsupported("core game map", "the written map could not be decoded")
    })
}

#[derive(Debug)]
struct StagedCacheFile {
    final_path: PathBuf,
    new_path: PathBuf,
    backup_path: PathBuf,
    had_old: bool,
    replace_if_appeared: bool,
    keep_live_backup: bool,
    backup_moved: bool,
    installed: bool,
}

impl StagedCacheFile {
    fn back_up_previous(&mut self) -> Result<()> {
        if self.keep_live_backup {
            let back_up = || -> std::io::Result<()> {
                #[cfg(unix)]
                if std::fs::symlink_metadata(&self.final_path)?
                    .file_type()
                    .is_symlink()
                {
                    let target = std::fs::read_link(&self.final_path)?;
                    return std::os::unix::fs::symlink(target, &self.backup_path);
                }
                std::fs::copy(&self.final_path, &self.backup_path).map(|_| ())
            };
            if let Err(error) = back_up() {
                let cause =
                    DegaussError::io("backing up the previous settings", &self.final_path, error);
                if let Err(cleanup) = std::fs::remove_file(&self.backup_path) {
                    if cleanup.kind() != std::io::ErrorKind::NotFound {
                        return Err(DegaussError::unsupported(
                            "settings backup",
                            format!(
                                "{cause}; removing incomplete backup {} failed: {cleanup}",
                                self.backup_path.display()
                            ),
                        ));
                    }
                }
                return Err(cause);
            }
        } else {
            std::fs::rename(&self.final_path, &self.backup_path).map_err(|error| {
                DegaussError::io("backing up the previous cache", &self.final_path, error)
            })?;
        }
        self.had_old = true;
        self.backup_moved = true;
        Ok(())
    }
}

/// Complete, synced and decoded cache files that have not changed any live
/// cache yet. Dropping the value cleans only this transaction's staging files.
#[derive(Debug)]
pub struct PreparedCacheGroup {
    directory: PathBuf,
    caches: Vec<StagedSystemCache>,
    /// CRC32 of each staged cache's bytes, in the order of `caches`: the
    /// marker the installed file will carry, known before it is installed.
    markers: Vec<u32>,
    files: Vec<StagedCacheFile>,
    finished: bool,
}

impl Drop for PreparedCacheGroup {
    fn drop(&mut self) {
        if !self.finished {
            let _ = restore_staged(&mut self.files);
            self.finished = true;
        }
    }
}

impl PreparedCacheGroup {
    /// Completed rows available for computing the matching index before any
    /// live file is replaced.
    pub fn caches(&self) -> &[StagedSystemCache] {
        &self.caches
    }

    /// The marker each staged cache will carry once installed, in the order
    /// of `caches`.
    pub fn markers(&self) -> &[u32] {
        &self.markers
    }

    /// Stage the matching index in the same rollback transaction as its rows.
    pub fn with_index(mut self, dir: &Path, index: &Index) -> Result<Self> {
        let bytes = postcard::to_stdvec(index)
            .map_err(|e| DegaussError::unsupported("cache index", e.to_string()))?;
        self.stage_extra_file(index_path(dir), &bytes, "index", false, |written| {
            postcard::from_bytes::<Index>(written).is_ok_and(|decoded| decoded.format == FORMAT)
        })?;
        Ok(self)
    }

    /// Stage one system's prepared Pack state, both files, in the same
    /// rollback transaction as its rows: the rows, the signature they were
    /// prepared against and the prepared presentation are one result, and
    /// none of them is installed without the others.
    pub fn with_pack_state(
        mut self,
        dir: &Path,
        id: &str,
        source: &[u8],
        prepared: &[u8],
    ) -> Result<Self> {
        self.stage_extra_file(
            artwork_pack_prepared_path(dir, id),
            prepared,
            "prepared",
            false,
            |written| matches!(decode_pack_prepared(written), Ok(Some(_))),
        )?;
        self.stage_extra_file(
            artwork_pack_source_path(dir, id),
            source,
            "state",
            false,
            |written| matches!(decode_pack_source(written), Ok(Some(_))),
        )?;
        Ok(self)
    }

    /// Keep a source or manual-match preference in the existing rollback group.
    pub fn with_settings(
        mut self,
        path: &Path,
        settings: &crate::settings::Settings,
    ) -> Result<Self> {
        self.stage_extra_file(
            path.to_path_buf(),
            settings.encode(path)?.as_bytes(),
            "settings",
            false,
            |written| {
                std::str::from_utf8(written)
                    .is_ok_and(|text| toml::from_str::<crate::settings::Settings>(text).is_ok())
            },
        )?;
        // The old overlay stays readable until the atomic replacement.
        self.files
            .last_mut()
            .expect("staged settings")
            .keep_live_backup = true;
        Ok(self)
    }

    /// Write one more file into the transaction: created beside its final
    /// path, synced, read back and decoded before it counts. Tracked from
    /// the moment it exists, so a failure after that cleans it up with the
    /// rest.
    fn stage_extra_file(
        &mut self,
        final_path: PathBuf,
        bytes: &[u8],
        what: &str,
        replace_if_appeared: bool,
        valid: impl FnOnce(&[u8]) -> bool,
    ) -> Result<()> {
        if self
            .files
            .iter()
            .any(|entry| entry.final_path == final_path)
        {
            return Err(DegaussError::unsupported(
                "cache transaction",
                format!("{} already staged", final_path.display()),
            ));
        }
        // Inspect the previous file before creating one, so a failed
        // metadata check cannot leave an untracked staging file behind.
        let had_old = path_exists(&final_path)?;
        let (new_path, backup_path) = loop {
            let serial = NEXT_CACHE_TRANSACTION.fetch_add(1, Ordering::Relaxed);
            let tag = format!("degauss-{what}-{}-{serial}", std::process::id());
            let new_path = final_path.with_extension(format!("{tag}.new"));
            let backup_path = final_path.with_extension(format!("{tag}.bak"));
            if !path_exists(&new_path)? && !path_exists(&backup_path)? {
                break (new_path, backup_path);
            }
        };
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&new_path)
            .map_err(|e| DegaussError::io("creating staged cache", &new_path, e))?;
        self.files.push(StagedCacheFile {
            had_old,
            final_path,
            new_path: new_path.clone(),
            backup_path,
            replace_if_appeared,
            keep_live_backup: false,
            backup_moved: false,
            installed: false,
        });
        use std::io::Write as _;
        file.write_all(bytes)
            .and_then(|_| file.sync_all())
            .map_err(|e| DegaussError::io("writing staged cache", &new_path, e))?;
        let written = std::fs::read(&new_path)
            .map_err(|e| DegaussError::io("validating staged cache", &new_path, e))?;
        if !valid(&written) {
            return Err(DegaussError::malformed(
                "staged cache",
                &new_path,
                "the written file could not be decoded",
            ));
        }
        Ok(())
    }

    /// Replace every member of the group as one transaction. If any member
    /// fails, every earlier member is restored before the error is returned.
    /// This handles observed I/O failures, not process termination or power
    /// loss between renames: no filesystem provides one atomic rename for
    /// this group, and no restart-recovery journal is written here.
    pub fn install(mut self) -> Result<(Vec<StagedSystemCache>, Vec<String>)> {
        let _search_guard = crate::explore::disk::before_source_write(&self.directory)?;
        let _core_game_writer = self
            .files
            .iter()
            .any(|entry| entry.replace_if_appeared)
            .then(lock_core_game_map_writer)
            .transpose()?;
        let install = (|| -> Result<()> {
            for entry in &mut self.files {
                let appeared = !entry.had_old && path_exists(&entry.final_path)?;
                if entry.had_old || (entry.replace_if_appeared && appeared) {
                    entry.back_up_previous()?;
                } else if appeared {
                    return Err(DegaussError::unsupported(
                        "cache transaction",
                        format!(
                            "{} appeared after the replacement was staged",
                            entry.final_path.display()
                        ),
                    ));
                }
                if let Err(error) = std::fs::rename(&entry.new_path, &entry.final_path) {
                    return Err(DegaussError::io(
                        "installing the staged cache",
                        &entry.final_path,
                        error,
                    ));
                }
                entry.installed = true;
            }
            Ok(())
        })();

        if let Err(error) = install {
            let restoration_problem = restore_staged(&mut self.files);
            self.finished = true;
            return match restoration_problem {
                Some(problem) => Err(DegaussError::unsupported(
                    "cache transaction",
                    format!("{error}; {problem}"),
                )),
                None => Err(error),
            };
        }

        let mut warnings = Vec::new();
        for entry in &self.files {
            if entry.keep_live_backup {
                let parent = entry
                    .final_path
                    .parent()
                    .filter(|parent| !parent.as_os_str().is_empty())
                    .unwrap_or_else(|| Path::new("."));
                if let Err(error) = std::fs::File::open(parent).and_then(|dir| dir.sync_all()) {
                    warnings.push(
                        DegaussError::io("flushing settings directory", parent, error).to_string(),
                    );
                }
            }
            if entry.had_old {
                if let Err(error) = std::fs::remove_file(&entry.backup_path) {
                    warnings.push(format!(
                        "could not remove old cache backup {}: {error}",
                        entry.backup_path.display()
                    ));
                }
            }
        }
        self.finished = true;
        Ok((std::mem::take(&mut self.caches), warnings))
    }
}

fn path_exists(path: &Path) -> Result<bool> {
    match std::fs::symlink_metadata(path) {
        Ok(_) => Ok(true),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(DegaussError::io(
            "checking cache transaction path",
            path,
            error,
        )),
    }
}

fn restore_staged(files: &mut [StagedCacheFile]) -> Option<String> {
    let mut restoration_problem = None;
    for entry in files.iter_mut().rev() {
        let kept_previous = entry.keep_live_backup && !entry.installed;
        if entry.installed {
            if !entry.keep_live_backup || !entry.backup_moved {
                if let Err(problem) = std::fs::remove_file(&entry.final_path) {
                    restoration_problem = Some(format!(
                        "removing newly installed {} failed: {problem}",
                        entry.final_path.display()
                    ));
                    continue;
                }
            }
            entry.installed = false;
        }
        if entry.backup_moved && kept_previous {
            if let Err(problem) = std::fs::remove_file(&entry.backup_path) {
                restoration_problem = Some(format!(
                    "removing unused settings backup {} failed: {problem}",
                    entry.backup_path.display()
                ));
            } else {
                entry.backup_moved = false;
            }
        } else if entry.backup_moved {
            if let Err(problem) = std::fs::rename(&entry.backup_path, &entry.final_path) {
                restoration_problem = Some(format!(
                    "restoring {} failed: {problem}",
                    entry.final_path.display()
                ));
            } else {
                entry.backup_moved = false;
            }
        }
        let _ = std::fs::remove_file(&entry.new_path);
    }
    restoration_problem
}

static NEXT_CACHE_TRANSACTION: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
const CACHE_WRITE_CHUNK: usize = 128 * 1024;

/// Write, flush, sync and decode every target file without mutating any live
/// cache. Intended for the source worker so the UI thread only performs the
/// short final rename transaction.
pub fn stage_transactional(
    dir: &Path,
    kind: CacheKind,
    caches: Vec<StagedSystemCache>,
    cancelled: &AtomicBool,
) -> Result<Option<PreparedCacheGroup>> {
    stage_transactional_observed(dir, kind, caches, cancelled, &mut |_| {})
}

/// Stage a cache group while reporting the number of canonical Arcade
/// descriptors inspected for the optional core-to-game lookup.
pub fn stage_transactional_observed(
    dir: &Path,
    kind: CacheKind,
    caches: Vec<StagedSystemCache>,
    cancelled: &AtomicBool,
    arcade_progress: &mut dyn FnMut(usize),
) -> Result<Option<PreparedCacheGroup>> {
    stage_transactional_with_tag_source_observed(
        dir,
        kind,
        caches,
        cancelled,
        || {
            let serial = NEXT_CACHE_TRANSACTION.fetch_add(1, Ordering::Relaxed);
            format!("degauss-{}-{serial}", std::process::id())
        },
        arcade_progress,
    )
}

#[cfg(test)]
fn stage_transactional_with_tag_source(
    dir: &Path,
    kind: CacheKind,
    caches: Vec<StagedSystemCache>,
    cancelled: &AtomicBool,
    next_tag: impl FnMut() -> String,
) -> Result<Option<PreparedCacheGroup>> {
    stage_transactional_with_tag_source_observed(
        dir,
        kind,
        caches,
        cancelled,
        next_tag,
        &mut |_| {},
    )
}

fn stage_transactional_with_tag_source_observed(
    dir: &Path,
    kind: CacheKind,
    caches: Vec<StagedSystemCache>,
    cancelled: &AtomicBool,
    mut next_tag: impl FnMut() -> String,
    arcade_progress: &mut dyn FnMut(usize),
) -> Result<Option<PreparedCacheGroup>> {
    let tag = loop {
        let tag = next_tag();
        if transaction_tag_is_available(dir, kind, &caches, &tag)? {
            break tag;
        }
    };
    stage_transactional_with_tag_observed(dir, kind, caches, cancelled, &tag, arcade_progress)
}

fn transaction_tag_is_available(
    dir: &Path,
    kind: CacheKind,
    caches: &[StagedSystemCache],
    tag: &str,
) -> Result<bool> {
    for (position, cache) in caches.iter().enumerate() {
        let final_path = path_for_kind(dir, kind, &cache.id);
        for path in [
            final_path.with_extension(format!("{tag}-{position}.new")),
            final_path.with_extension(format!("{tag}-{position}.bak")),
        ] {
            match std::fs::symlink_metadata(&path) {
                Ok(_) => return Ok(false),
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                Err(error) => {
                    return Err(DegaussError::io(
                        "checking a cache transaction path",
                        &path,
                        error,
                    ));
                }
            }
        }
    }
    Ok(true)
}

#[cfg(test)]
fn stage_transactional_with_tag(
    dir: &Path,
    kind: CacheKind,
    caches: Vec<StagedSystemCache>,
    cancelled: &AtomicBool,
    tag: &str,
) -> Result<Option<PreparedCacheGroup>> {
    stage_transactional_with_tag_observed(dir, kind, caches, cancelled, tag, &mut |_| {})
}

fn stage_transactional_with_tag_observed(
    dir: &Path,
    kind: CacheKind,
    caches: Vec<StagedSystemCache>,
    cancelled: &AtomicBool,
    tag: &str,
    arcade_progress: &mut dyn FnMut(usize),
) -> Result<Option<PreparedCacheGroup>> {
    if caches.is_empty() {
        return Err(DegaussError::unsupported(
            "cache transaction",
            "no cache files were supplied",
        ));
    }
    let mut prepared = PreparedCacheGroup {
        directory: dir.to_path_buf(),
        caches,
        markers: Vec::new(),
        files: Vec::new(),
        finished: false,
    };
    for (position, cache) in prepared.caches.iter().enumerate() {
        if cancelled.load(Ordering::Relaxed) {
            return Ok(None);
        }
        let id = &cache.id;
        let final_path = path_for_kind(dir, kind, id);
        let parent = final_path.parent().unwrap_or(Path::new("."));
        std::fs::create_dir_all(parent)
            .map_err(|error| DegaussError::io("making the cache folder", parent, error))?;
        let new_path = final_path.with_extension(format!("{tag}-{position}.new"));
        let backup_path = final_path.with_extension(format!("{tag}-{position}.bak"));
        let bytes = encode_for(kind, cache)?;
        prepared.markers.push(crc32fast::hash(&bytes));
        let had_old = path_exists(&final_path)?;
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&new_path)
            .map_err(|error| DegaussError::io("creating staged cache", &new_path, error))?;
        prepared.files.push(StagedCacheFile {
            had_old,
            final_path,
            new_path: new_path.clone(),
            backup_path,
            replace_if_appeared: false,
            keep_live_backup: false,
            installed: false,
            backup_moved: false,
        });
        use std::io::Write as _;
        for chunk in bytes.chunks(CACHE_WRITE_CHUNK) {
            if cancelled.load(Ordering::Relaxed) {
                return Ok(None);
            }
            file.write_all(chunk)
                .map_err(|error| DegaussError::io("writing staged cache", &new_path, error))?;
        }
        file.sync_all()
            .map_err(|error| DegaussError::io("syncing staged cache", &new_path, error))?;
        drop(file);
        if cancelled.load(Ordering::Relaxed) {
            return Ok(None);
        }
        let written = std::fs::read(&new_path)
            .map_err(|error| DegaussError::io("validating staged cache", &new_path, error))?;
        if !validate_encoded(kind, &written) {
            return Err(DegaussError::malformed(
                "staged cache",
                &new_path,
                "the written cache could not be decoded",
            ));
        }
    }
    let mut missing = crate::arcade_roms::Missing::new();
    let arcade_map = prepared
        .caches
        .iter()
        .find(|cache| cache.id.eq_ignore_ascii_case("Arcade"))
        .and_then(|cache| {
            build_core_game_map_observed(
                &cache.cache,
                cancelled,
                arcade_progress,
                Some((
                    &mut crate::arcade_roms::Lookup::new(Path::new("/media/fat")),
                    &mut missing,
                )),
            )
        });
    if cancelled.load(Ordering::Relaxed) {
        return Ok(None);
    }
    if let Some(map) = arcade_map {
        let rom_bytes = postcard::to_stdvec(&missing)
            .map_err(|error| DegaussError::unsupported("Arcade ROM check", error.to_string()))?;
        prepared.stage_extra_file(
            dir.join(crate::arcade_roms::FILE),
            &rom_bytes,
            "arcade-roms",
            true,
            |written| postcard::from_bytes::<crate::arcade_roms::Missing>(written).is_ok(),
        )?;
        let bytes = postcard::to_stdvec(&map).map_err(|error| {
            DegaussError::unsupported("core game map", format!("writing the map: {error}"))
        })?;
        prepared.stage_extra_file(
            core_game_map_path(dir),
            &bytes,
            "core-games",
            true,
            |written| {
                postcard::from_bytes::<CoreGameMap>(written)
                    .is_ok_and(|decoded| decoded.format == CORE_GAME_MAP_FORMAT)
            },
        )?;
    }
    Ok(Some(prepared))
}

/// Convenience for callers that do not need the worker/UI staging boundary.
#[cfg(test)]
pub fn install_transactional(
    dir: &Path,
    kind: CacheKind,
    caches: &[StagedSystemCache],
) -> Result<Vec<String>> {
    let cancelled = AtomicBool::new(false);
    let prepared = stage_transactional(dir, kind, caches.to_vec(), &cancelled)?
        .ok_or_else(|| DegaussError::unsupported("cache transaction", "staging was cancelled"))?;
    prepared.install().map(|(_, warnings)| warnings)
}

/// Commit a complete system scan and its summary together. Written as
/// the ordinary system file, or as the Pack cache's rows without a
/// preparation: no fingerprints, and not complete, for a system whose
/// Pack is prepared only when its user says so.
pub fn save_system_with_index(
    dir: &Path,
    kind: CacheKind,
    id: &str,
    cache: &SystemCache,
    index: &Index,
) -> Result<Vec<String>> {
    let staged = StagedSystemCache {
        id: id.to_string(),
        cache: cache.clone(),
        fingerprints: ContentFingerprints::new(),
        fingerprints_complete: false,
    };
    stage_transactional(dir, kind, vec![staged], &AtomicBool::new(false))?
        .ok_or_else(|| DegaussError::unsupported("cache transaction", "cancelled"))?
        .with_index(dir, index)?
        .install()
        .map(|(_, warnings)| warnings)
}

/// Bumped when the shape of a state file changes. The source state's
/// version doubles as the matching policy's: a mapping prepared under an
/// older policy reads as no state, and is prepared again.
const PACK_SOURCE_FORMAT: u32 = 1;
const PACK_TYPED_SOURCE_FORMAT: u32 = 2;
const PACK_PREPARED_FORMAT: u32 = 1;

/// A Pack the user let Degauss prepare for one system, and what it was
/// prepared against. Written with the prepared rows, in the same
/// transaction as the source-neutral cache, so the next entry can tell
/// from stats alone whether the rows still stand.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
pub struct AcceptedSource {
    /// Stored in the outer typed record; legacy Box Art bodies stay unchanged.
    #[serde(skip)]
    pub picture_type: crate::artwork_pack::PictureType,
    pub docs_root: String,
    /// The synopsis language the rows were prepared for, normalised.
    pub language: Option<String>,
    /// The source as it was read, or nothing when it could not be
    /// fingerprinted whole; nothing reads as changed.
    pub signature: Option<crate::artwork_pack::SourceFingerprint>,
    /// The marker of the `<id>.bin` the rows were prepared from.
    pub cache_marker: u32,
    pub health: crate::artwork_pack::ProviderHealth,
    pub diagnostics: Vec<String>,
    /// Rows the preparation left without Pack data because their own
    /// descriptor could not be read. A count only: the paths are in the
    /// log of the run that prepared them.
    pub skipped_entries: u32,
}

/// A Pack state the user chose not to prepare: Not Now for a Pack never
/// prepared, Keep Current for a change to a prepared one. Remembered so
/// the same unchanged state is not asked about at every entry.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
pub struct DeclinedSource {
    pub docs_root: String,
    pub language: Option<String>,
    pub signature: Option<crate::artwork_pack::SourceFingerprint>,
    /// The `<id>.bin` marker the decline was made against, when there was
    /// a prepared cache to keep.
    pub cache_marker: Option<u32>,
}

/// What is known about one system's Automatic or explicit Pack decision.
#[derive(Serialize, Deserialize, Debug, Clone, Default, PartialEq, Eq)]
pub struct PackSourceState {
    pub accepted: Option<AcceptedSource>,
    pub declined: Option<DeclinedSource>,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
struct PackSourceFile {
    format: u32,
    state: PackSourceState,
}

/// The prepared presentation of every matched row, keyed by how the row is
/// started, exactly as the worker's map is held in memory.
pub type PackPreparedMap =
    std::collections::HashMap<crate::browse::Launch, crate::artwork_pack::PackPresentation>;

#[derive(Serialize, Deserialize, Debug, Clone)]
struct PackPreparedFile {
    format: u32,
    prepared: PackPreparedMap,
}

/// `<id>.source.bin` beside `<id>.bin`: small, read at startup for every
/// Automatic member and at every entry.
pub fn artwork_pack_source_path(dir: &Path, id: &str) -> PathBuf {
    artwork_pack_system_path(dir, id).with_extension("source.bin")
}

/// `<id>.prepared.bin` beside `<id>.bin`: read only when the system is
/// entered on the unchanged path, or a favourite or the screensaver needs
/// its rows.
pub fn artwork_pack_prepared_path(dir: &Path, id: &str) -> PathBuf {
    artwork_pack_system_path(dir, id).with_extension("prepared.bin")
}

pub fn encode_pack_source(state: &PackSourceState) -> Result<Vec<u8>> {
    let picture_type = state
        .accepted
        .as_ref()
        .map(|accepted| accepted.picture_type)
        .unwrap_or_default();
    let encoded = if picture_type == crate::artwork_pack::PictureType::BoxArt {
        postcard::to_stdvec(&PackSourceFile {
            format: PACK_SOURCE_FORMAT,
            state: state.clone(),
        })
    } else {
        postcard::to_stdvec(&(PACK_TYPED_SOURCE_FORMAT, state, picture_type))
    };
    encoded.map_err(|error| DegaussError::unsupported("artwork pack state", error.to_string()))
}

/// The same shape as [`PackPreparedFile`], borrowed: the map handed in
/// is encoded as it is, not copied into an owned file first.
#[derive(Serialize)]
struct PackPreparedFileRef<'a> {
    format: u32,
    prepared: &'a PackPreparedMap,
}

pub fn encode_pack_prepared(prepared: &PackPreparedMap) -> Result<Vec<u8>> {
    postcard::to_stdvec(&PackPreparedFileRef {
        format: PACK_PREPARED_FORMAT,
        prepared,
    })
    .map_err(|error| DegaussError::unsupported("artwork pack state", error.to_string()))
}

/// The version written at the front of a state file, read on its own
/// before the body: a file written under another version is told apart
/// from one of this version that is cut short or damaged.
fn written_format(bytes: &[u8]) -> std::result::Result<u32, postcard::Error> {
    postcard::take_from_bytes::<u32>(bytes).map(|(format, _)| format)
}

fn decode_pack_source(
    bytes: &[u8],
) -> std::result::Result<Option<PackSourceState>, postcard::Error> {
    match written_format(bytes)? {
        PACK_SOURCE_FORMAT => {
            let mut file: PackSourceFile = postcard::from_bytes(bytes)?;
            if let Some(accepted) = &mut file.state.accepted {
                accepted.picture_type = accepted
                    .signature
                    .as_ref()
                    .map(crate::artwork_pack::SourceFingerprint::picture_type)
                    .unwrap_or_default();
            }
            Ok(Some(file.state))
        }
        PACK_TYPED_SOURCE_FORMAT => {
            let (_, mut state, picture_type): (
                u32,
                PackSourceState,
                crate::artwork_pack::PictureType,
            ) = postcard::from_bytes(bytes)?;
            if let Some(accepted) = &mut state.accepted {
                accepted.picture_type = picture_type;
            }
            Ok(Some(state))
        }
        _ => Ok(None),
    }
}

fn decode_pack_prepared(
    bytes: &[u8],
) -> std::result::Result<Option<PackPreparedMap>, postcard::Error> {
    if written_format(bytes)? != PACK_PREPARED_FORMAT {
        return Ok(None);
    }
    let file: PackPreparedFile = postcard::from_bytes(bytes)?;
    Ok(Some(file.prepared))
}

/// Read a state file. A missing file is the ordinary case and says
/// nothing. One that is there but cannot be read, or that carries this
/// version and does not decode (cut short, or damaged), is an error for
/// the caller to show: what was decided is unknown, and a question or a
/// preparation in its place would write over the decision. One written
/// under another version of the state or the matching policy is by
/// design read as no state and prepared again; the log says so.
fn load_state_file<T>(
    path: &Path,
    decode: impl FnOnce(&[u8]) -> std::result::Result<Option<T>, postcard::Error>,
) -> Result<Option<T>> {
    let bytes = match std::fs::read(path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => {
            return Err(DegaussError::io(
                "reading the Artwork Pack state",
                path,
                error,
            ))
        }
    };
    let decoded = decode(&bytes)
        .map_err(|error| DegaussError::malformed("Artwork Pack state", path, error.to_string()))?;
    if decoded.is_none() {
        crate::note(&format!(
            "artwork pack state {}: written under another version, read as no state, prepared again on consent",
            path.display()
        ));
    }
    Ok(decoded)
}

pub fn load_pack_source_state(dir: &Path, id: &str) -> Result<Option<PackSourceState>> {
    load_state_file(&artwork_pack_source_path(dir, id), decode_pack_source)
}

pub fn load_pack_prepared_map(dir: &Path, id: &str) -> Result<Option<PackPreparedMap>> {
    load_state_file(&artwork_pack_prepared_path(dir, id), decode_pack_prepared)
}

/// Attach an identity to the same bytes being decoded, without reopening the
/// prepared map. Ordinary readers have no need to fingerprint their data.
pub(crate) fn load_pack_prepared_map_with<T>(
    dir: &Path,
    id: &str,
    identify: impl FnOnce(&[u8]) -> T,
) -> Result<Option<(PackPreparedMap, T)>> {
    load_state_file(&artwork_pack_prepared_path(dir, id), |bytes| {
        Ok(decode_pack_prepared(bytes)?.map(|map| (map, identify(bytes))))
    })
}

/// The decision file alone: a decline, or a refreshed signature, changes
/// nothing about the prepared rows.
pub fn save_pack_source_state(dir: &Path, id: &str, state: &PackSourceState) -> Result<()> {
    let _guard = crate::explore::disk::before_source_write(dir)?;
    write_pack_source_state(dir, id, state)
}
fn write_pack_source_state(dir: &Path, id: &str, state: &PackSourceState) -> Result<()> {
    write(
        &artwork_pack_source_path(dir, id),
        &encode_pack_source(state)?,
    )
}

/// Both state files, the rows first: a crash between the two leaves rows
/// without a decision, which is read as no state, never a decision
/// without rows.
pub fn save_pack_state(
    dir: &Path,
    id: &str,
    state: &PackSourceState,
    prepared: &PackPreparedMap,
) -> Result<()> {
    let _guard = crate::explore::disk::before_source_write(dir)?;
    write(
        &artwork_pack_prepared_path(dir, id),
        &encode_pack_prepared(prepared)?,
    )?;
    write_pack_source_state(dir, id, state)
}

/// Stage a manual match and its settings using the existing rollback group.
/// No source-neutral cache is rebuilt and no cache format is changed.
pub fn prepare_pack_match(
    dir: &Path,
    id: &str,
    map: &PackPreparedMap,
    settings_path: &Path,
    settings: &crate::settings::Settings,
) -> Result<PreparedCacheGroup> {
    let mut staged = PreparedCacheGroup {
        directory: dir.to_path_buf(),
        caches: Vec::new(),
        markers: Vec::new(),
        files: Vec::new(),
        finished: false,
    };
    staged.stage_extra_file(
        artwork_pack_prepared_path(dir, id),
        &encode_pack_prepared(map)?,
        "prepared",
        false,
        |written| matches!(decode_pack_prepared(written), Ok(Some(_))),
    )?;
    staged.with_settings(settings_path, settings)
}

/// When a folder itself last changed, seconds since the epoch, or 0.
///
/// A directory's own mtime moves when an entry is added or removed from it,
/// and not when something changes inside a subdirectory. That is
/// enough to skip a folder that has not moved, and not enough to notice one
/// that changed three folders down, which is why a rebuild walks rather
/// than trusting it.
pub fn mtime_of(path: &Path) -> i64 {
    let Ok(meta) = std::fs::metadata(path) else {
        return 0;
    };
    let Ok(time) = meta.modified() else {
        return 0;
    };
    time.duration_since(std::time::UNIX_EPOCH)
        .map(|since| since.as_secs() as i64)
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_default_index_round_trips_as_the_existing_cache_format() {
        let index = super::Index::default();
        assert_eq!(index.format, super::FORMAT);
        let bytes = postcard::to_stdvec(&index).unwrap();
        let restored: super::Index = postcard::from_bytes(&bytes).unwrap();
        assert_eq!(restored.format, super::FORMAT);
        assert!(restored.systems.is_empty());
    }

    #[test]
    fn the_core_catalogue_is_additive_to_the_existing_index_cache() {
        let store = temp("core-catalogue");
        let mut index = Index::new();
        index.systems.insert(
            "NES".into(),
            Summary {
                games: 12,
                folders: 1,
            },
        );
        save_index(&store, &index).unwrap();
        let catalogue = crate::systems::CoreCatalogue {
            format: crate::systems::CoreCatalogue::FORMAT,
            entries: vec![crate::systems::CoreEntry {
                name: "NES".into(),
                category: "Console".into(),
                variant: crate::systems::CoreVariant::Standard,
                path: PathBuf::from("/_Console/NES.rbf"),
                logo_id: Some("NES".into()),
            }],
        };
        save_core_catalogue(&store, &catalogue).unwrap();

        assert_eq!(load_index(&store).unwrap().systems["NES"].games, 12);
        assert_eq!(load_core_catalogue(&store), Some(catalogue.clone()));
        assert_ne!(index_path(&store), core_catalogue_path(&store));

        let stale = crate::systems::CoreCatalogue {
            format: crate::systems::CoreCatalogue::FORMAT - 1,
            entries: catalogue.entries.clone(),
        };
        std::fs::write(
            core_catalogue_path(&store),
            postcard::to_stdvec(&stale).unwrap(),
        )
        .unwrap();
        assert!(load_core_catalogue(&store).is_none());
        assert_eq!(load_index(&store).unwrap().systems["NES"].games, 12);

        let future = crate::systems::CoreCatalogue {
            format: crate::systems::CoreCatalogue::FORMAT + 1,
            entries: catalogue.entries,
        };
        std::fs::write(
            core_catalogue_path(&store),
            postcard::to_stdvec(&future).unwrap(),
        )
        .unwrap();
        assert!(load_core_catalogue(&store).is_none());
        std::fs::remove_dir_all(store).unwrap();
    }

    #[test]
    fn arcade_cache_publishes_only_canonical_core_game_matches() {
        let root = temp("core-game-map");
        let arcade = root.join("_Arcade");
        let alternatives = arcade.join("_alternatives");
        std::fs::create_dir_all(&alternatives).unwrap();
        let one = arcade.join("One.mra");
        let two = arcade.join("Two.mra");
        let other = arcade.join("Other.mra");
        let duplicate = alternatives.join("Duplicate.mra");
        let broken = arcade.join("Broken.mra");
        for (path, core) in [
            (&one, "OnlyCore"),
            (&two, "SharedCore"),
            (&other, "SharedCore"),
            (&duplicate, "OnlyCore"),
        ] {
            std::fs::write(
                path,
                format!("<mistergamedescription><rbf>_Arcade/cores/{core}</rbf></mistergamedescription>"),
            )
            .unwrap();
        }
        std::fs::write(&broken, b"<not-xml").unwrap();
        let row = |path: &Path| Row {
            name: path.file_stem().unwrap().to_string_lossy().into_owned(),
            sort_key: String::new(),
            kind: Kind::Play(Launch::File(path.to_path_buf())),
            cover: None,
            genre: None,
            favorite: false,
            below: None,
            details: Default::default(),
        };
        let cache = SystemCache {
            format: FORMAT,
            folders: BTreeMap::from([
                (
                    Place::Dir(arcade.clone()).key(),
                    Folder {
                        mtime: 0,
                        rows: [&one, &two, &other, &broken]
                            .into_iter()
                            .map(|path| row(path))
                            .collect(),
                        games: 4,
                    },
                ),
                (
                    Place::Dir(alternatives).key(),
                    Folder {
                        mtime: 0,
                        rows: vec![row(&duplicate)],
                        games: 1,
                    },
                ),
            ]),
        };
        let store = root.join("cache");
        let mut progress = Vec::new();
        let (_, warnings) = stage_transactional_observed(
            &store,
            CacheKind::Gamelist,
            vec![StagedSystemCache {
                id: "Arcade".into(),
                cache,
                fingerprints: Default::default(),
                fingerprints_complete: false,
            }],
            &AtomicBool::new(false),
            &mut |checked| progress.push(checked),
        )
        .unwrap()
        .unwrap()
        .install()
        .unwrap();
        let map = load_core_game_map(&store).unwrap();
        assert_eq!(map.paths("onlycore"), std::slice::from_ref(&one));
        assert_eq!(map.paths("sharedcore"), [other.clone(), two.clone()]);
        assert!(map.paths("missing").is_empty());
        assert_eq!(progress, [0, 4]);
        assert!(
            warnings.is_empty(),
            "the optional map does not change normal indexing warnings"
        );
        std::fs::remove_file(core_game_map_path(&store)).unwrap();
        let arcade_cache = load_system(&store, "Arcade").unwrap();
        let restored = ensure_core_game_map(&store, &arcade_cache, &AtomicBool::new(false))
            .unwrap()
            .unwrap();
        assert_eq!(restored.paths("onlycore"), [one]);
        assert_eq!(restored.paths("sharedcore"), [other, two]);
        assert!(core_game_map_path(&store).is_file());
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn arcade_sidecar_that_appears_after_staging_is_replaced_transactionally() {
        let root = temp("core-game-map-race");
        let arcade = root.join("_Arcade");
        std::fs::create_dir_all(&arcade).unwrap();
        let game = arcade.join("Current.mra");
        std::fs::write(
            &game,
            b"<mistergamedescription><rbf>_Arcade/cores/CurrentCore</rbf></mistergamedescription>",
        )
        .unwrap();
        let cache = SystemCache {
            format: FORMAT,
            folders: BTreeMap::from([(
                Place::Dir(arcade).key(),
                Folder {
                    mtime: 0,
                    rows: vec![Row {
                        name: "Current".into(),
                        sort_key: String::new(),
                        kind: Kind::Play(Launch::File(game.clone())),
                        cover: None,
                        genre: None,
                        favorite: false,
                        below: None,
                        details: Default::default(),
                    }],
                    games: 1,
                },
            )]),
        };
        let store = root.join("cache");
        let prepared = stage_transactional(
            &store,
            CacheKind::Gamelist,
            vec![StagedSystemCache {
                id: "Arcade".into(),
                cache,
                fingerprints: Default::default(),
                fingerprints_complete: false,
            }],
            &AtomicBool::new(false),
        )
        .unwrap()
        .unwrap();

        let lazy_map = CoreGameMap {
            format: CORE_GAME_MAP_FORMAT,
            by_identity: BTreeMap::from([(
                "stale".into(),
                vec![PathBuf::from("/_Arcade/Stale.mra")],
            )]),
        };
        write(
            &core_game_map_path(&store),
            &postcard::to_stdvec(&lazy_map).unwrap(),
        )
        .unwrap();

        let (_, warnings) = prepared.install().unwrap();
        let installed = load_core_game_map(&store).unwrap();
        assert_eq!(installed.paths("currentcore"), [game]);
        assert!(installed.paths("stale").is_empty());
        assert!(warnings.is_empty());
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn lazy_arcade_sidecar_save_preserves_a_map_that_won_the_write_race() {
        let store = temp("core-game-map-lazy-race");
        let installed = CoreGameMap {
            format: CORE_GAME_MAP_FORMAT,
            by_identity: BTreeMap::from([(
                "current".into(),
                vec![PathBuf::from("/_Arcade/Current.mra")],
            )]),
        };
        write(
            &core_game_map_path(&store),
            &postcard::to_stdvec(&installed).unwrap(),
        )
        .unwrap();
        let stale = CoreGameMap {
            format: CORE_GAME_MAP_FORMAT,
            by_identity: BTreeMap::from([(
                "stale".into(),
                vec![PathBuf::from("/_Arcade/Stale.mra")],
            )]),
        };

        let saved = save_core_game_map_if_missing(&store, &stale).unwrap();
        assert_eq!(saved, installed);
        assert_eq!(load_core_game_map(&store), Some(installed));
        std::fs::remove_dir_all(store).unwrap();
    }

    use super::*;
    use crate::config::SystemConfig;

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("degauss-cache-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn system(dir: &Path) -> SystemConfig {
        SystemConfig {
            preserve_rbf_stem: false,
            name: "Test".into(),
            path: dir.to_string_lossy().into_owned(),
            extensions: vec!["d64".into()],
            rbf: "_Computer/Test".into(),
            launch: Vec::new(),
            setname: None,
            same_dir: false,
            compatible_cores: Vec::new(),
            minimum_build: None,
            skip_folders: Vec::new(),
            extra_paths: Vec::new(),
        }
    }

    fn root_row(path: &str, below: Option<usize>) -> Row {
        Row {
            name: path.to_string(),
            sort_key: path.to_string(),
            kind: Kind::Enter(Place::Dir(path.into())),
            cover: None,
            genre: None,
            favorite: false,
            below,
            details: Default::default(),
        }
    }

    #[test]
    fn rebuilding_arcade_rechecks_archives_without_removing_indexed_games() {
        let root = temp("arcade-zip-rebuild");
        let arcade = root.join("_Arcade");
        std::fs::create_dir_all(arcade.join("mame")).unwrap();
        let game = arcade.join("A game.mra");
        let zip = arcade.join("mame/degauss-cache-rebuild-fixture.zip");
        std::fs::write(&game, r#"<misterromdescription><rom zip="degauss-cache-rebuild-fixture.zip"><part name="rom.bin"/></rom></misterromdescription>"#).unwrap();
        let mut config = system(&arcade);
        config.extensions = vec!["mra".into()];
        let cache = build_system(&Library::open(&config).unwrap());
        for kind in [CacheKind::Gamelist, CacheKind::ArtworkPack] {
            let store = root.join(format!("index-{kind:?}"));
            let rebuild =
                || save_system_with_index(&store, kind, "Arcade", &cache, &Index::new()).unwrap();
            rebuild();
            assert_eq!(
                crate::arcade_roms::read(&store).unwrap().unwrap(),
                [game.clone()].into()
            );
            std::fs::write(&zip, b"").unwrap();
            let cancelled = AtomicBool::new(true);
            let staged = StagedSystemCache {
                id: "Arcade".into(),
                cache: cache.clone(),
                fingerprints: Default::default(),
                fingerprints_complete: false,
            };
            assert!(stage_transactional(&store, kind, vec![staged], &cancelled)
                .unwrap()
                .is_none());
            assert!(crate::arcade_roms::read(&store)
                .unwrap()
                .unwrap()
                .contains(&game));
            rebuild();
            assert!(crate::arcade_roms::read(&store)
                .unwrap()
                .unwrap()
                .is_empty());
            assert_eq!(cache.get(&Place::Dir(arcade.clone())).unwrap().games, 1);
            assert!(path_for_kind(&store, kind, "Arcade").is_file());
            std::fs::remove_file(&zip).unwrap();
            std::fs::write(store.join(crate::arcade_roms::FILE), [0xff]).unwrap();
            assert!(crate::arcade_roms::read(&store).is_err());
        }
        std::fs::remove_dir_all(root).unwrap();
    }

    fn roots_cache(rows: Vec<Row>) -> SystemCache {
        SystemCache {
            format: FORMAT,
            folders: BTreeMap::from([(
                Place::Roots.key(),
                Folder {
                    mtime: 0,
                    games: rows.iter().filter_map(|row| row.below).sum(),
                    rows,
                },
            )]),
        }
    }

    #[test]
    fn one_content_contributing_root_opens_directly_from_the_existing_cache() {
        let cache = roots_cache(vec![root_row("sd", Some(0)), root_row("usb", Some(7))]);

        assert_eq!(
            cache.navigation_start(&Place::Roots),
            Place::Dir("usb".into())
        );
    }

    #[test]
    fn multiple_content_contributing_roots_keep_the_folder_chooser() {
        let cache = roots_cache(vec![root_row("sd", Some(1)), root_row("usb", Some(7))]);

        assert_eq!(cache.navigation_start(&Place::Roots), Place::Roots);
    }

    #[test]
    fn empty_or_unproven_multi_root_caches_keep_the_folder_chooser() {
        let empty = roots_cache(vec![root_row("sd", Some(0)), root_row("usb", Some(0))]);
        let unknown = roots_cache(vec![root_row("sd", Some(0)), root_row("usb", None)]);
        let missing = SystemCache {
            format: FORMAT,
            folders: BTreeMap::new(),
        };

        for cache in [&empty, &unknown, &missing] {
            assert_eq!(cache.navigation_start(&Place::Roots), Place::Roots);
        }
    }

    #[test]
    fn a_configured_single_root_is_never_changed_or_touched_on_disk() {
        let configured = Place::Dir("/path/that/does/not/exist".into());
        let cache = roots_cache(vec![root_row("other", Some(4))]);

        assert_eq!(cache.navigation_start(&configured), configured);
    }

    #[test]
    fn nested_content_in_one_real_root_opens_that_root_without_flattening_it() {
        let first = temp("navigation-empty-root");
        let second = temp("navigation-nested-root");
        std::fs::create_dir_all(second.join("Region/Series")).unwrap();
        std::fs::write(second.join("Region/Series/Game.d64"), b"game").unwrap();
        let mut config = system(&first);
        config.extra_paths = vec![second.to_string_lossy().into_owned()];
        let library = Library::open(&config).unwrap();
        let cache = build_system(&library);

        assert_eq!(
            cache.navigation_start(&Place::Roots),
            Place::Dir(second.clone())
        );
        assert!(
            cache
                .get(&Place::Dir(second.join("Region/Series")))
                .is_some(),
            "the cached hierarchy remains intact below the skipped chooser"
        );

        std::fs::remove_dir_all(first).ok();
        std::fs::remove_dir_all(second).ok();
    }

    #[test]
    fn the_count_under_a_folder_adds_up_what_is_below_it() {
        // Two games at the top and three more two folders down. The answer
        // to "is there anything in here" has to survive the depth, because
        // that is what decides whether the folder is shown at all.
        let dir = temp("counts");
        std::fs::create_dir_all(dir.join("USA/Good")).unwrap();
        std::fs::write(dir.join("one.d64"), b"x").unwrap();
        std::fs::write(dir.join("two.d64"), b"x").unwrap();
        for n in 0..3 {
            std::fs::write(dir.join(format!("USA/Good/g{n}.d64")), b"x").unwrap();
        }
        std::fs::create_dir_all(dir.join("Empty/AlsoEmpty")).unwrap();

        let library = Library::open(&system(&dir)).unwrap();
        let cache = build_system(&library);
        let start = library.start();

        assert_eq!(
            cache.summary(&start).games,
            5,
            "two at the top, three below"
        );

        let top = cache.get(&start).expect("the top folder");
        let usa = top.rows.iter().find(|row| row.name == "USA").expect("USA");
        assert_eq!(usa.below, Some(3));
        let empty = top
            .rows
            .iter()
            .find(|row| row.name == "Empty")
            .expect("Empty");
        assert_eq!(empty.below, Some(0), "nothing below it at any depth");

        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn one_game_zip_is_cached_in_its_parent_with_member_warnings_preserved() {
        let games = temp("single-game-zip");
        let archive = games.join("Only.zip");
        std::fs::write(
            &archive,
            crate::zip::tests_archive(&["nested/Game.d64", "inner.zip"], false),
        )
        .unwrap();
        let library = Library::open(&system(&games)).unwrap();
        let mut warnings = Vec::new();
        let cache = build_system_checked(&library, &mut warnings).unwrap();

        let root = cache.get(&library.start()).expect("system root");
        assert_eq!(root.games, 1);
        assert_eq!(root.rows.len(), 1);
        assert_eq!(
            root.rows[0].kind,
            Kind::Play(crate::browse::Launch::File(archive.join("nested/Game.d64")))
        );
        assert_eq!(
            cache.folders.len(),
            1,
            "the unreachable archive and member directories are not cached"
        );
        assert_eq!(
            warnings,
            [format!(
                "{}: 1 member skipped: nested archive member is unsupported by MiSTer Main",
                archive.display()
            )],
            "flattening must not hide a rejected companion"
        );
        std::fs::remove_dir_all(games).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn a_favourites_cache_skips_native_cores_links_and_legacy_loops() {
        let card = temp("favourites-cores-loop");
        let favorites = card.join("_@Favorites");
        let arcade_cores = card.join("_Arcade/cores");
        std::fs::create_dir_all(favorites.join("_Games/Nested")).unwrap();
        std::fs::create_dir_all(&arcade_cores).unwrap();
        std::fs::write(arcade_cores.join("Support.rbf"), b"rbf").unwrap();
        std::os::unix::fs::symlink(&arcade_cores, favorites.join("cores")).unwrap();
        std::os::unix::fs::symlink(&arcade_cores, arcade_cores.join("cores")).unwrap();
        std::fs::write(favorites.join("_Games/Nested/Game.mgl"), b"mgl").unwrap();

        let mut config = system(&favorites);
        config.extensions = vec!["rbf".into(), "mra".into(), "mgl".into()];
        config.skip_folders = vec!["cores".into()];
        let library = Library::open(&config).unwrap();
        let mut warnings = Vec::new();
        let cache = build_system_checked(&library, &mut warnings)
            .expect("support links do not fail refresh");

        assert_eq!(cache.summary(&library.start()).games, 1);
        assert!(
            warnings.is_empty(),
            "support links are skipped without warnings"
        );
        assert!(cache.folders.values().all(|folder| {
            folder
                .rows
                .iter()
                .all(|row| row.name != "cores" && row.name != "Support")
        }));
        std::fs::remove_dir_all(card).ok();
    }

    #[cfg(unix)]
    #[test]
    fn arcade_skips_only_its_top_level_cores_support_folder() {
        let card = temp("arcade-cores-loop");
        let arcade = card.join("_Arcade");
        let cores = arcade.join("cores");
        let organised = arcade.join("_Organized");
        let alternatives = arcade.join("_alternatives");
        std::fs::create_dir_all(&cores).unwrap();
        std::fs::create_dir_all(organised.join("cores")).unwrap();
        std::fs::create_dir_all(&alternatives).unwrap();
        std::fs::write(cores.join("Support.rbf"), b"rbf").unwrap();
        std::os::unix::fs::symlink(&cores, cores.join("cores")).unwrap();
        for path in [
            arcade.join("Root.mra"),
            organised.join("Game.mra"),
            organised.join("cores/Nested.mra"),
        ] {
            std::fs::write(path, b"<misterromdescription/>").unwrap();
        }
        std::fs::write(alternatives.join("Alt.mgl"), b"<mistergamedescription/>").unwrap();

        let mut config = system(&arcade);
        config.name = "Arcade".into();
        config.extensions = vec!["mra".into(), "mgl".into()];
        config.rbf.clear();
        let library = Library::open(&config).unwrap();
        let (rows, _) = library.list(&library.start(), true).unwrap();
        assert!(rows.iter().any(|row| row.name == "_Organized"));
        assert!(rows.iter().any(|row| row.name == "_alternatives"));
        assert!(!rows.iter().any(|row| row.name == "cores"));
        let (nested, _) = library.list(&Place::Dir(organised.clone()), true).unwrap();
        assert!(nested.iter().any(|row| row.name == "cores"));

        let mut warnings = Vec::new();
        let cache = build_system_checked(&library, &mut warnings)
            .expect("Arcade rescan must not follow a support-folder loop");
        assert_eq!(cache.summary(&library.start()).games, 4);
        assert!(!cache.folders.contains_key(&Place::Dir(cores).key()));
        assert!(cache.folders.contains_key(&Place::Dir(organised).key()));
        assert!(cache.folders.contains_key(&Place::Dir(alternatives).key()));
        assert!(warnings.is_empty());
        std::fs::remove_dir_all(card).unwrap();
    }

    #[test]
    fn games_inside_a_folder_full_of_pictures_are_still_counted() {
        // The DOS core keeps its games in a folder called media, which is
        // the name every other system gives its artwork. Nothing may skip a
        // folder because of what it is called.
        let dir = temp("games-in-media");
        std::fs::create_dir_all(dir.join("media/stunts")).unwrap();
        std::fs::write(dir.join("media/stunts/stunts.d64"), b"x").unwrap();
        let library = Library::open(&system(&dir)).unwrap();
        let cache = build_system(&library);
        assert_eq!(cache.summary(&library.start()).games, 1);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn what_is_written_down_reads_back_the_same() {
        let dir = temp("roundtrip");
        std::fs::write(dir.join("one.d64"), b"x").unwrap();
        let library = Library::open(&system(&dir)).unwrap();
        let built = build_system(&library);

        let store = temp("roundtrip-store");
        save_system(&store, "Test", &built).unwrap();
        let read = load_system(&store, "Test").expect("reads back");
        assert_eq!(read.folders.len(), built.folders.len());
        assert_eq!(
            read.summary(&library.start()).games,
            built.summary(&library.start()).games
        );

        std::fs::remove_dir_all(&dir).ok();
        std::fs::remove_dir_all(&store).ok();
    }

    #[test]
    fn refreshing_one_system_leaves_the_rest_of_the_index_alone() {
        // Favouriting rewrites one system's summary in the index that is
        // already there. The refresh must never be built from Index::new(),
        // which would wipe every other system: the untouched summaries have
        // to survive the trip through the file identical.
        let store = temp("index-refresh");
        let mut index = Index::new();
        index.systems.insert(
            "A".into(),
            Summary {
                games: 3,
                folders: 1,
            },
        );
        index.systems.insert(
            "Favorites".into(),
            Summary {
                games: 0,
                folders: 1,
            },
        );
        save_index(&store, &index).unwrap();

        let mut index = load_index(&store).expect("reads back");
        index.systems.insert(
            "Favorites".into(),
            Summary {
                games: 1,
                folders: 1,
            },
        );
        save_index(&store, &index).unwrap();

        let read = load_index(&store).expect("reads back again");
        assert_eq!(
            read.systems.get("A"),
            Some(&Summary {
                games: 3,
                folders: 1
            }),
            "the system that was not touched"
        );
        assert_eq!(
            read.systems.get("Favorites"),
            Some(&Summary {
                games: 1,
                folders: 1
            }),
            "the system that was"
        );
        std::fs::remove_dir_all(&store).ok();
    }

    #[test]
    fn a_card_that_was_never_indexed_offers_no_index_to_fold_into() {
        // A single-system refresh folds its summary into the index that
        // is already there, and refresh_system asks this exact question
        // first. With no index on disk the answer must stay None on every
        // asking: an index conjured here would reach the disk holding one
        // system, and startup trusts an index that exists, so every other
        // system would come up missing after a restart.
        let store = temp("index-none");
        assert!(load_index(&store).is_none(), "nothing to fold into");
        assert!(load_index(&store).is_none(), "and asking created nothing");
        std::fs::remove_dir_all(&store).ok();
    }

    #[test]
    fn a_rebuilt_system_cache_counts_a_file_written_after_the_first_build() {
        // Adding a favourite is the one moment Degauss knows a folder on
        // the card changed, and the answer to that is building this one
        // system's cache again. The rebuilt cache has to see the new file,
        // or the shelf keeps showing yesterday's favourites.
        let dir = temp("rebuild-sees-more");
        std::fs::write(dir.join("one.d64"), b"x").unwrap();
        let library = Library::open(&system(&dir)).unwrap();
        let before = build_system(&library).summary(&library.start()).games;

        std::fs::write(dir.join("two.d64"), b"x").unwrap();
        let library = Library::open(&system(&dir)).unwrap();
        let after = build_system(&library).summary(&library.start()).games;

        assert_eq!(after, before + 1);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn a_non_utf8_filename_does_not_prevent_either_cache_from_being_written() {
        use std::os::unix::ffi::OsStringExt;

        let games = temp("non-utf8-game");
        let store = temp("non-utf8-cache");
        std::fs::write(games.join("Good.d64"), b"game").unwrap();
        let invalid = std::ffi::OsString::from_vec(b"Bad-\xff.d64".to_vec());
        std::fs::write(games.join(invalid), b"game").unwrap();
        let config = system(&games);

        for kind in [CacheKind::Gamelist, CacheKind::ArtworkPack] {
            let library = match kind {
                CacheKind::Gamelist => Library::open(&config).unwrap(),
                CacheKind::ArtworkPack => {
                    Library::open_source_neutral(&config, Default::default()).unwrap()
                }
            };
            let cache = build_system(&library);
            assert_eq!(cache.summary(&library.start()).games, 1);
            install_transactional(
                &store,
                kind,
                &[StagedSystemCache {
                    id: "Test".into(),
                    cache,
                    fingerprints: ContentFingerprints::new(),
                    fingerprints_complete: false,
                }],
            )
            .unwrap();
            let loaded = match kind {
                CacheKind::Gamelist => load_system(&store, "Test"),
                CacheKind::ArtworkPack => load_artwork_pack_system(&store, "Test"),
            }
            .expect("the cache with a healthy game reloads");
            assert_eq!(loaded.summary(&library.start()).games, 1);
        }

        std::fs::remove_dir_all(games).unwrap();
        std::fs::remove_dir_all(store).unwrap();
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn a_non_utf8_folder_omits_its_subtree_without_changing_other_counts() {
        use std::os::unix::ffi::OsStringExt;

        let games = temp("non-utf8-folder");
        std::fs::write(games.join("Pokémon.d64"), b"game").unwrap();
        std::fs::create_dir_all(games.join("Valid")).unwrap();
        std::fs::write(games.join("Valid/Good.d64"), b"game").unwrap();
        let invalid = std::ffi::OsString::from_vec(b"Bad-\xff".to_vec());
        let bad_folder = games.join(invalid);
        std::fs::create_dir_all(&bad_folder).unwrap();
        std::fs::write(bad_folder.join("Hidden.d64"), b"game").unwrap();

        let library = Library::open(&system(&games)).unwrap();
        for _ in 0..2 {
            let cache = build_system(&library);
            assert_eq!(cache.summary(&library.start()).games, 2);
            let root = cache.get(&library.start()).unwrap();
            assert_eq!(root.rows.len(), 2);
            assert!(root.rows.iter().any(|row| row.name == "Pokémon"));
            assert!(root
                .rows
                .iter()
                .any(|row| row.name == "Valid" && row.below == Some(1)));
        }

        std::fs::remove_dir_all(games).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn a_non_utf8_artwork_path_does_not_remove_the_playable_row() {
        use std::os::unix::ffi::OsStringExt;

        let game = PathBuf::from("/games/Good.d64");
        let mut row = Row {
            name: "Good".into(),
            sort_key: "good".into(),
            kind: Kind::Play(Launch::File(game.clone())),
            cover: Some(PathBuf::from(std::ffi::OsString::from_vec(
                b"/docs/Bad-\xff.jpg".to_vec(),
            ))),
            genre: None,
            favorite: false,
            below: None,
            details: Default::default(),
        };
        omit_non_utf8_cover(&mut row);
        assert_eq!(row.kind, Kind::Play(Launch::File(game)));
        assert!(row.cover.is_none());
    }

    #[test]
    fn a_file_written_by_another_version_is_ignored_rather_than_misread() {
        let store = temp("wrong-format");
        let stale = SystemCache {
            format: FORMAT + 1,
            folders: BTreeMap::new(),
        };
        save_system(&store, "Test", &stale).unwrap();
        assert!(load_system(&store, "Test").is_none());
        std::fs::remove_dir_all(&store).ok();
    }

    #[test]
    fn artwork_pack_cache_is_separate_and_keeps_only_source_neutral_data() {
        let games = temp("pack-separate-games");
        let rom = games.join("Disk Game.d64");
        std::fs::write(&rom, b"rom").unwrap();
        let library = Library::open_source_neutral(&system(&games), Default::default()).unwrap();
        let built = build_system(&library);
        let store = temp("pack-separate-store");
        save_system(&store, "Test", &built).unwrap();
        let legacy_before = std::fs::read(system_path(&store, "Test")).unwrap();
        let fingerprints = ContentFingerprints::from([(
            rom.to_string_lossy().into_owned(),
            ContentFingerprint {
                size: 3,
                modified_seconds: 1,
                modified_nanos: 2,
                crc32: 0x1234_5678,
            },
        )]);
        install_transactional(
            &store,
            CacheKind::ArtworkPack,
            &[StagedSystemCache {
                id: "Test".into(),
                cache: built.clone(),
                fingerprints: fingerprints.clone(),
                fingerprints_complete: true,
            }],
        )
        .unwrap();

        assert_eq!(
            std::fs::read(system_path(&store, "Test")).unwrap(),
            legacy_before,
            "writing the Pack cache must not rewrite the released cache"
        );
        let read = load_artwork_pack_data(&store, "Test").expect("Pack cache reads");
        assert_eq!(read.fingerprints, fingerprints);
        assert!(read.fingerprints_complete);
        let bytes = std::fs::read(artwork_pack_system_path(&store, "Test")).unwrap();
        for forbidden in ["Transient Pack Key", "Pack synopsis", "/docs/Test/Artwork"] {
            assert!(
                !bytes
                    .windows(forbidden.len())
                    .any(|window| window == forbidden.as_bytes()),
                "Pack presentation must not be serialized: {forbidden}"
            );
        }
        std::fs::remove_dir_all(games).ok();
        std::fs::remove_dir_all(store).ok();
    }

    fn staged(id: &str) -> StagedSystemCache {
        StagedSystemCache {
            id: id.to_string(),
            cache: SystemCache {
                format: FORMAT,
                folders: BTreeMap::new(),
            },
            fingerprints: ContentFingerprints::new(),
            fingerprints_complete: true,
        }
    }

    #[test]
    fn failed_neogeo_mvs_install_restores_both_shared_group_caches() {
        let store = temp("neogeo-group-rollback");
        let first = artwork_pack_system_path(&store, "NeoGeo");
        let second = artwork_pack_system_path(&store, "NeoGeoMVS");
        std::fs::create_dir_all(first.parent().unwrap()).unwrap();
        std::fs::write(&first, b"old-first").unwrap();
        std::fs::write(&second, b"old-second").unwrap();

        let cancelled = AtomicBool::new(false);
        let prepared = stage_transactional_with_tag(
            &store,
            CacheKind::ArtworkPack,
            vec![staged("NeoGeo"), staged("NeoGeoMVS")],
            &cancelled,
            "rollback",
        )
        .unwrap()
        .unwrap();
        let first_new = prepared.files[0].new_path.clone();
        let first_backup = prepared.files[0].backup_path.clone();
        let second_new = prepared.files[1].new_path.clone();
        let blocked_backup = prepared.files[1].backup_path.clone();
        std::fs::create_dir(&blocked_backup).unwrap();

        let error = prepared
            .install()
            .expect_err("the occupied second backup path must fail the transaction");
        assert!(error.to_string().contains("backing up the previous cache"));
        assert_eq!(std::fs::read(&first).unwrap(), b"old-first");
        assert_eq!(std::fs::read(&second).unwrap(), b"old-second");
        assert!(!first_new.exists());
        assert!(!first_backup.exists());
        assert!(!second_new.exists());
        assert!(blocked_backup.is_dir());
        std::fs::remove_dir_all(store).ok();
    }

    #[test]
    fn failed_staging_cleans_earlier_new_files_without_touching_the_blocker() {
        let store = temp("transaction-stage-cleanup");
        let first = artwork_pack_system_path(&store, "First");
        let second = artwork_pack_system_path(&store, "Second");
        std::fs::create_dir_all(first.parent().unwrap()).unwrap();
        let first_new = first.with_extension("stage-cleanup-0.new");
        let second_new = second.with_extension("stage-cleanup-1.new");
        std::fs::write(&second_new, b"pre-existing blocker").unwrap();

        let cancelled = AtomicBool::new(false);
        stage_transactional_with_tag(
            &store,
            CacheKind::ArtworkPack,
            vec![staged("First"), staged("Second")],
            &cancelled,
            "stage-cleanup",
        )
        .expect_err("the occupied second staging path must fail");
        assert!(!first_new.exists());
        assert_eq!(std::fs::read(&second_new).unwrap(), b"pre-existing blocker");
        std::fs::remove_dir_all(store).ok();
    }

    #[test]
    fn a_reused_process_tag_skips_stale_new_and_backup_paths() {
        let store = temp("transaction-tag-reuse");
        let first = artwork_pack_system_path(&store, "First");
        let second = artwork_pack_system_path(&store, "Second");
        std::fs::create_dir_all(first.parent().unwrap()).unwrap();
        let stale_new = first.with_extension("reused-0.new");
        let stale_backup = second.with_extension("reused-1.bak");
        std::fs::write(&stale_new, b"interrupted replacement").unwrap();
        std::fs::write(&stale_backup, b"previous live cache").unwrap();
        let fresh_first = first.with_extension("fresh-0.new");
        let fresh_second = second.with_extension("fresh-1.new");
        let mut tags = ["reused", "fresh"].into_iter();

        let cancelled = AtomicBool::new(false);
        let prepared = stage_transactional_with_tag_source(
            &store,
            CacheKind::ArtworkPack,
            vec![staged("First"), staged("Second")],
            &cancelled,
            || tags.next().expect("the fresh tag must be available").into(),
        )
        .unwrap()
        .unwrap();

        assert_eq!(
            std::fs::read(&stale_new).unwrap(),
            b"interrupted replacement"
        );
        assert_eq!(
            std::fs::read(&stale_backup).unwrap(),
            b"previous live cache"
        );
        assert!(fresh_first.exists());
        assert!(fresh_second.exists());
        drop(prepared);
        assert!(!fresh_first.exists());
        assert!(!fresh_second.exists());
        std::fs::remove_dir_all(store).ok();
    }

    #[test]
    fn staging_does_not_change_the_live_cache_before_install() {
        let store = temp("transaction-not-live-before-install");
        let final_path = artwork_pack_system_path(&store, "Test");
        std::fs::create_dir_all(final_path.parent().unwrap()).unwrap();
        std::fs::write(&final_path, b"old-complete-cache").unwrap();
        let cancelled = AtomicBool::new(false);

        let prepared = stage_transactional_with_tag(
            &store,
            CacheKind::ArtworkPack,
            vec![staged("Test")],
            &cancelled,
            "not-live",
        )
        .unwrap()
        .unwrap();

        assert_eq!(std::fs::read(&final_path).unwrap(), b"old-complete-cache");
        assert!(prepared.files[0].new_path.is_file());
        let (_, warnings) = prepared.install().unwrap();
        assert!(warnings.is_empty());
        assert!(load_artwork_pack_data(&store, "Test").is_some());
        std::fs::remove_dir_all(store).ok();
    }

    #[test]
    fn dropping_a_prepared_group_removes_only_its_staging_files() {
        let store = temp("transaction-drop-cleanup");
        let final_path = artwork_pack_system_path(&store, "Test");
        std::fs::create_dir_all(final_path.parent().unwrap()).unwrap();
        std::fs::write(&final_path, b"old-complete-cache").unwrap();
        let cancelled = AtomicBool::new(false);
        let prepared = stage_transactional_with_tag(
            &store,
            CacheKind::ArtworkPack,
            vec![staged("Test")],
            &cancelled,
            "drop-cleanup",
        )
        .unwrap()
        .unwrap();
        let new_path = prepared.files[0].new_path.clone();
        assert!(new_path.is_file());

        drop(prepared);

        assert!(!new_path.exists());
        assert_eq!(std::fs::read(&final_path).unwrap(), b"old-complete-cache");
        std::fs::remove_dir_all(store).ok();
    }

    #[test]
    fn cancellation_during_a_directory_walk_returns_no_partial_cache() {
        let games = temp("cancel-mid-walk");
        for folder in ["A", "B", "C"] {
            std::fs::create_dir_all(games.join(folder)).unwrap();
            std::fs::write(games.join(folder).join("Game.d64"), b"rom").unwrap();
        }
        let library = Library::open_source_neutral(&system(&games), Default::default()).unwrap();
        let cancelled = AtomicBool::new(false);

        let built =
            build_system_controlled(&library, &cancelled, &mut Vec::new(), &mut |folders, _| {
                if folders >= 1 {
                    cancelled.store(true, Ordering::Relaxed);
                }
            })
            .unwrap();

        assert!(built.is_none());
        std::fs::remove_dir_all(games).ok();
    }

    #[test]
    fn folder_observation_precedes_reading_and_preserves_cache_bytes() {
        let games = temp("observed-walk");
        let child = games.join("Child");
        std::fs::create_dir_all(&child).unwrap();
        std::fs::write(child.join("Game.d64"), b"rom").unwrap();
        let library = Library::open_source_neutral(&system(&games), Default::default()).unwrap();
        let original = build_system_checked(&library, &mut Vec::new()).unwrap();
        let mut events = Vec::new();
        let observed = build_system_observed(
            &library,
            &AtomicBool::new(false),
            &mut Vec::new(),
            &mut |place, folders, found, starting| {
                events.push((place.clone(), folders, found, starting));
            },
        )
        .unwrap()
        .unwrap();
        assert_eq!(
            postcard::to_stdvec(&original).unwrap(),
            postcard::to_stdvec(&observed).unwrap()
        );
        assert_eq!(events[0], (library.start(), 0, 0, true));
        let entered = events
            .iter()
            .position(|event| event.0 == Place::Dir(child.clone()) && event.3)
            .unwrap();
        let finished = events
            .iter()
            .position(|event| event.0 == Place::Dir(child.clone()) && !event.3)
            .unwrap();
        assert!(entered < finished);
        assert_eq!(events.last().unwrap().2, 1);
        std::fs::remove_dir_all(games).unwrap();
    }

    #[test]
    fn cancellation_from_pre_read_observer_prevents_the_read() {
        let games = temp("cancel-before-read");
        let library = Library::open_source_neutral(&system(&games), Default::default()).unwrap();
        std::fs::remove_dir(&games).unwrap();
        std::fs::write(&games, b"not a directory").unwrap();
        let cancelled = AtomicBool::new(false);
        let result = build_system_observed(
            &library,
            &cancelled,
            &mut Vec::new(),
            &mut |_, _, _, starting| {
                assert!(starting);
                cancelled.store(true, Ordering::Relaxed);
            },
        );
        assert!(
            result.unwrap().is_none(),
            "cancellation must run before the failing read_dir call"
        );
        std::fs::remove_file(games).unwrap();
    }

    #[test]
    fn an_unreadable_nested_branch_fails_instead_of_becoming_an_empty_cache() {
        let games = temp("nested-read-failure");
        let not_a_directory = games.join("not-a-directory");
        std::fs::write(&not_a_directory, b"file").unwrap();
        let library = Library::open_source_neutral(&system(&games), Default::default()).unwrap();
        let cancelled = AtomicBool::new(false);
        let mut cache = SystemCache {
            format: FORMAT,
            folders: BTreeMap::new(),
        };
        let mut seen = Vec::new();
        let mut folders = 0;
        let mut games_done = 0;

        let error = walk_controlled(
            &library,
            &Place::Dir(not_a_directory),
            1,
            &mut cache,
            &mut seen,
            &cancelled,
            &mut Vec::new(),
            &mut folders,
            &mut games_done,
            &mut |_, _, _, _| {},
        )
        .unwrap_err();

        assert!(error.to_string().contains("reading folder"));
        assert!(cache.folders.is_empty());
        std::fs::remove_dir_all(games).ok();
    }

    #[test]
    fn successful_rebuild_removes_deleted_files_and_zip_members_without_touching_other_systems() {
        let games = temp("rebuild-removal-games");
        let store = temp("rebuild-removal-store");
        std::fs::write(games.join("Keep.d64"), b"rom").unwrap();
        std::fs::write(games.join("Remove.d64"), b"rom").unwrap();
        std::fs::write(
            games.join("Set.zip"),
            crate::zip::tests_archive(&["One.d64", "Two.d64"], false),
        )
        .unwrap();
        let library = Library::open(&system(&games)).unwrap();
        let initial = build_system_checked(&library, &mut Vec::new()).unwrap();
        let mut index = Index::new();
        index
            .systems
            .insert("Test".into(), initial.summary(&library.start()));
        index.systems.insert(
            "Untouched".into(),
            Summary {
                games: 7,
                folders: 2,
            },
        );
        save_system_with_index(&store, CacheKind::Gamelist, "Test", &initial, &index).unwrap();
        std::fs::write(system_path(&store, "Untouched"), b"other-cache-bytes").unwrap();
        let independent = artwork_pack_system_path(&store, "Test");
        std::fs::create_dir_all(independent.parent().unwrap()).unwrap();
        std::fs::write(&independent, b"independent-pack").unwrap();
        assert_eq!(index.systems["Test"].games, 4);

        std::fs::remove_file(games.join("Remove.d64")).unwrap();
        std::fs::write(
            games.join("Set.zip"),
            crate::zip::tests_archive(&["One.d64"], false),
        )
        .unwrap();
        let mut warnings = Vec::new();
        let rebuilt =
            build_system_checked(&Library::open(&system(&games)).unwrap(), &mut warnings).unwrap();
        assert!(warnings.is_empty(), "{warnings:?}");
        index
            .systems
            .insert("Test".into(), rebuilt.summary(&library.start()));
        assert!(
            save_system_with_index(&store, CacheKind::Gamelist, "Test", &rebuilt, &index)
                .unwrap()
                .is_empty()
        );
        let reloaded = load_system(&store, "Test").unwrap();
        assert_eq!(reloaded.summary(&library.start()).games, 2);
        assert_eq!(load_index(&store).unwrap().systems["Test"].games, 2);
        assert_eq!(load_index(&store).unwrap().systems["Untouched"].games, 7);
        assert_eq!(
            std::fs::read(system_path(&store, "Untouched")).unwrap(),
            b"other-cache-bytes"
        );
        assert_eq!(std::fs::read(independent).unwrap(), b"independent-pack");
        std::fs::remove_dir_all(games).unwrap();
        std::fs::remove_dir_all(store).unwrap();
    }

    /// An archive that stops holding together is left out with a warning
    /// and the system is written down without it, but not before: the
    /// previous complete cache and index stay until the new scan is
    /// published as one transaction, and a system whose only content was
    /// that archive completes with nothing, warned about, rather than
    /// looking like a healthy empty system.
    #[test]
    fn malformed_nested_archive_is_skipped_with_a_warning_until_published() {
        let games = temp("failed-rebuild-games");
        let store = temp("failed-rebuild-store");
        std::fs::create_dir_all(games.join("Nested")).unwrap();
        let archive = games.join("Nested/Set.zip");
        std::fs::write(&archive, crate::zip::tests_archive(&["Game.d64"], false)).unwrap();
        let library = Library::open(&system(&games)).unwrap();
        let old = build_system_checked(&library, &mut Vec::new()).unwrap();
        let mut index = Index::new();
        index
            .systems
            .insert("Test".into(), old.summary(&library.start()));
        save_system_with_index(&store, CacheKind::Gamelist, "Test", &old, &index).unwrap();
        let old_cache_bytes = std::fs::read(system_path(&store, "Test")).unwrap();
        let old_index_bytes = std::fs::read(index_path(&store)).unwrap();
        std::fs::write(&archive, b"broken archive").unwrap();
        let mut warnings = Vec::new();
        let rebuilt =
            build_system_checked(&Library::open(&system(&games)).unwrap(), &mut warnings).unwrap();
        assert_eq!(warnings.len(), 1, "{warnings:?}");
        assert!(
            warnings[0].starts_with(&format!("{}: skipped: ", archive.display())),
            "{warnings:?}"
        );
        assert!(warnings[0].contains("end-of-directory"), "{warnings:?}");
        assert_eq!(rebuilt.summary(&library.start()).games, 0);
        assert!(
            !rebuilt
                .folders
                .contains_key(&Place::Archive(archive.clone()).key()),
            "a rejected archive must not be written down as a folder"
        );
        let nested = rebuilt
            .get(&Place::Dir(games.join("Nested")))
            .expect("the folder holding the archive is still written down");
        assert!(nested.rows.is_empty(), "{:?}", nested.rows);
        assert_eq!(nested.games, 0);
        assert_eq!(
            std::fs::read(system_path(&store, "Test")).unwrap(),
            old_cache_bytes,
            "scanning publishes nothing by itself"
        );
        assert_eq!(std::fs::read(index_path(&store)).unwrap(), old_index_bytes);
        assert_eq!(load_index(&store).unwrap().systems["Test"].games, 1);
        index
            .systems
            .insert("Test".into(), rebuilt.summary(&library.start()));
        save_system_with_index(&store, CacheKind::Gamelist, "Test", &rebuilt, &index).unwrap();
        assert_eq!(load_index(&store).unwrap().systems["Test"].games, 0);
        assert_eq!(
            load_system(&store, "Test")
                .unwrap()
                .summary(&library.start())
                .games,
            0
        );
        std::fs::remove_dir_all(games).unwrap();
        std::fs::remove_dir_all(store).unwrap();
    }

    /// A structurally corrupt archive costs the system only that archive,
    /// whichever way its directory fails to hold together: the healthy file
    /// beside it and the healthy archive beside it are written down, nothing
    /// of the rejected one is (not a folder key, not a row, not a count),
    /// and one warning names it. The mutations are the ones the reader's
    /// own tests refuse; this is where refusing them has to reach the
    /// system as a skipped archive rather than a failed build.
    #[test]
    fn a_corrupt_archive_is_skipped_and_its_siblings_are_written_down() {
        let healthy = crate::zip::tests_archive(&["One.d64", "Two.d64"], false);
        let classic = crate::zip::tests_archive(&["Game.d64", "Plain.d64"], false);
        let zip64 = crate::zip::tests_archive(&["Game.d64"], true);
        let central = |bytes: &[u8]| {
            bytes
                .windows(4)
                .position(|b| b == [0x50, 0x4b, 0x01, 0x02])
                .unwrap()
        };
        let end64 = zip64
            .windows(4)
            .position(|b| b == [0x50, 0x4b, 6, 6])
            .unwrap();
        let eocd = classic.len() - 22;
        // Tag, the archive to start from, the bytes to change (none means
        // truncate it by half) and the reason the warning has to carry.
        type Mutation<'a> = (&'a str, &'a [u8], &'a [(usize, u8)], &'a str);
        let mutations: [Mutation; 9] = [
            (
                "truncated",
                &healthy,
                &[],
                "no valid end-of-directory record",
            ),
            (
                "garbage",
                b"broken archive",
                &[],
                "no valid end-of-directory record",
            ),
            (
                "signature",
                &classic,
                &[(central(&classic), 0)],
                "invalid central-directory signature",
            ),
            (
                "count",
                &classic,
                &[(eocd + 8, 9), (eocd + 10, 9)],
                "central-directory size, count or offset is inconsistent",
            ),
            (
                "offset",
                &classic,
                &[(eocd + 16, 1)],
                "central-directory size, count or offset is inconsistent",
            ),
            (
                "zip64-record",
                &zip64,
                &[(end64 + 4, 43)],
                "invalid ZIP64 end record",
            ),
            (
                "multi-disk",
                &classic,
                &[(eocd + 4, 1)],
                "multi-disk archive",
            ),
            (
                "masked-header",
                &classic,
                &[(central(&classic) + 9, 32)],
                "masked local header",
            ),
            (
                "sentinel-disk",
                &classic,
                &[
                    (central(&classic) + 34, 0xff),
                    (central(&classic) + 35, 0xff),
                ],
                "member starts on another disk",
            ),
        ];
        for (tag, original, changes, reason) in mutations {
            let games = temp(&format!("corrupt-archive-{tag}"));
            std::fs::write(games.join("Healthy.d64"), b"rom").unwrap();
            std::fs::write(games.join("Good.zip"), &healthy).unwrap();
            let broken = games.join("Broken.zip");
            let mut bytes = original.to_vec();
            if changes.is_empty() {
                bytes.truncate(bytes.len() / 2);
            }
            for (offset, value) in changes {
                bytes[*offset] = *value;
            }
            std::fs::write(&broken, &bytes).unwrap();
            let library = Library::open(&system(&games)).unwrap();
            let mut warnings = Vec::new();
            let cache = build_system_checked(&library, &mut warnings)
                .unwrap_or_else(|error| panic!("{tag}: the system failed: {error}"));
            assert_eq!(cache.summary(&library.start()).games, 3, "{tag}");
            let top = cache.get(&library.start()).unwrap();
            assert_eq!(
                top.rows
                    .iter()
                    .map(|row| row.name.as_str())
                    .collect::<Vec<_>>(),
                ["Good", "Healthy"],
                "{tag}: the rejected archive has no row"
            );
            assert_eq!(top.rows[0].below, Some(2), "{tag}");
            assert!(
                !cache
                    .folders
                    .contains_key(&Place::Archive(broken.clone()).key()),
                "{tag}"
            );
            assert!(
                cache
                    .folders
                    .contains_key(&Place::Archive(games.join("Good.zip")).key()),
                "{tag}"
            );
            assert_eq!(warnings.len(), 1, "{tag}: {warnings:?}");
            assert!(
                warnings[0].starts_with(&format!("{}: skipped: ", broken.display()))
                    && warnings[0].contains(reason),
                "{tag}: {warnings:?}"
            );
            std::fs::remove_dir_all(games).unwrap();
        }
    }

    /// Several rejected archives in one folder each lose exactly their own
    /// row. The rows are taken out by position once the folder is walked,
    /// so a folder holding rejected archives before, between and after
    /// the ones it keeps is where a position out of step would drop a
    /// healthy archive's sole game or publish a rejected archive.
    #[test]
    fn several_rejected_archives_in_one_folder_each_lose_only_their_own_row() {
        let games = temp("several-rejected-archives");
        let healthy = crate::zip::tests_archive(&["One.d64"], false);
        let broken = ["A-Broken.zip", "M-Broken.zip", "Z-Broken.zip"];
        for name in broken {
            std::fs::write(games.join(name), b"broken archive").unwrap();
        }
        for name in ["B-Good.zip", "N-Good.zip"] {
            std::fs::write(games.join(name), &healthy).unwrap();
        }
        std::fs::write(games.join("Plain.d64"), b"rom").unwrap();
        let library = Library::open(&system(&games)).unwrap();
        let mut warnings = Vec::new();
        let cache = build_system_checked(&library, &mut warnings).unwrap();
        assert_eq!(cache.summary(&library.start()).games, 3);
        let top = cache.get(&library.start()).unwrap();
        assert_eq!(
            top.rows
                .iter()
                .map(|row| (row.name.as_str(), row.below))
                .collect::<Vec<_>>(),
            [("One", None), ("One", None), ("Plain", None)]
        );
        assert_eq!(warnings.len(), 3, "{warnings:?}");
        for name in broken {
            let prefix = format!("{}: skipped: ", games.join(name).display());
            assert!(
                warnings.iter().any(|warning| warning.starts_with(&prefix)),
                "{name}: {warnings:?}"
            );
            assert!(!cache
                .folders
                .contains_key(&Place::Archive(games.join(name)).key()));
        }
        std::fs::remove_dir_all(games).unwrap();
    }

    /// The summary on screen is one line per archive and reason; the log
    /// is where the complete diagnostic lives for the run, so a skipped
    /// member has to be there with its name and reason, and a skipped
    /// archive with its error. Only what the log gains during the build
    /// counts, searched by this fixture's own paths, because the log is
    /// shared by every test that writes one and kept across runs. The
    /// launch check of a retained member reads the archive again and must
    /// not repeat the member block: a start resolves every favourite in an
    /// archive through that read.
    #[test]
    fn every_skip_is_in_the_log_with_the_member_or_the_archive_and_its_reason() {
        let games = temp("skips-in-the-log");
        let broken = games.join("Broken.zip");
        std::fs::write(&broken, b"broken archive").unwrap();
        let held = games.join("Held.zip");
        std::fs::write(
            &held,
            crate::zip::tests_archive(&["Game.d64", "inner.zip"], false),
        )
        .unwrap();
        // The log may not exist yet on a fresh machine; `note` creates it.
        let log_since = |from: usize| {
            let log = std::fs::read_to_string(crate::log_path()).unwrap_or_default();
            log[from.min(log.len())..].to_string()
        };
        let before = log_since(0).len();
        let library = Library::open(&system(&games)).unwrap();
        let mut warnings = Vec::new();
        let cache = build_system_checked(&library, &mut warnings).unwrap();
        assert_eq!(cache.summary(&library.start()).games, 1);
        assert_eq!(warnings.len(), 2, "{warnings:?}");
        let log = log_since(before);
        let member = format!(
            "zip          {}: member inner.zip: nested archive member is unsupported by MiSTer Main",
            held.display()
        );
        assert!(
            log.lines().any(|line| line == member),
            "no line {member:?} in the log"
        );
        let skipped = format!("zip          {}: skipped: ", broken.display());
        let error = log
            .lines()
            .find_map(|line| line.strip_prefix(&skipped))
            .unwrap_or_else(|| panic!("no line starting {skipped:?} in the log"));
        assert!(
            error.contains(&broken.display().to_string()) && error.contains("malformed"),
            "the archive line carries the complete error: {error:?}"
        );
        let before = log_since(0).len();
        crate::zip::validate_member(&held.join("Game.d64")).unwrap();
        let held_line = format!("zip          {}: ", held.display());
        assert!(
            !log_since(before)
                .lines()
                .any(|line| line.starts_with(&held_line)),
            "the launch check wrote the archive's members again"
        );
        std::fs::remove_dir_all(games).unwrap();
    }

    /// An archive that fails after part of it was walked (here, one taken
    /// away between two of its folders) is taken back whole, and the
    /// progress figures go back with it: the dashboard must not end on more
    /// games than the cache it announces holds. The member line its
    /// listing put in the summary goes back too: an archive nothing is
    /// published from is reported once, as skipped, not also as holding a
    /// skipped member.
    #[test]
    fn a_skipped_archive_takes_its_progress_counts_back_with_it() {
        let games = temp("skipped-archive-progress");
        std::fs::write(games.join("Plain.d64"), b"rom").unwrap();
        let archive = games.join("Gone.zip");
        let plain = |name: &'static [u8]| crate::zip::TestEntry {
            name,
            flags: 0,
            method: 0,
            extra: &[],
        };
        std::fs::write(
            &archive,
            crate::zip::tests_archive_entries(
                &[
                    plain(b"a/one.d64"),
                    plain(b"b/two.d64"),
                    crate::zip::TestEntry {
                        name: b"locked.d64",
                        flags: 1,
                        method: 0,
                        extra: &[],
                    },
                ],
                false,
            ),
        )
        .unwrap();
        let library = Library::open(&system(&games)).unwrap();
        let mut warnings = Vec::new();
        let mut last = None;
        let cache = build_system_observed(
            &library,
            &AtomicBool::new(false),
            &mut warnings,
            &mut |place, folders, found, starting| {
                if starting
                    && matches!(place, Place::ArchiveDirectory { prefix, .. } if prefix == "b")
                {
                    assert_eq!(found, 1, "a/one.d64 was counted before b was entered");
                    std::fs::remove_file(&archive).unwrap();
                }
                last = Some((folders, found));
            },
        )
        .unwrap()
        .unwrap();
        assert_eq!(cache.summary(&library.start()).games, 1);
        assert_eq!(last, Some((cache.folders.len(), 1)));
        assert_eq!(
            warnings.len(),
            1,
            "the line for locked.d64 must go back with the archive: {warnings:?}"
        );
        assert!(
            warnings[0].starts_with(&format!("{}: skipped: ", archive.display())),
            "{warnings:?}"
        );
        std::fs::remove_dir_all(games).unwrap();
    }

    /// Main splits its target at the first `.zip`, so an archive inside an
    /// archive can never be launched: that member is left out, the
    /// supported member beside it is written down and counted, and the
    /// warning says which archive and why.
    #[test]
    fn an_inner_archive_member_is_skipped_and_the_outer_members_are_kept() {
        let games = temp("inner-archive-member");
        let outer = games.join("Outer.zip");
        std::fs::write(
            &outer,
            crate::zip::tests_archive(&["Game.d64", "inner.zip", "Other.d64"], false),
        )
        .unwrap();
        let library = Library::open(&system(&games)).unwrap();
        let mut warnings = Vec::new();
        let cache = build_system_checked(&library, &mut warnings).unwrap();
        assert_eq!(cache.summary(&library.start()).games, 2);
        let inside = cache.get(&Place::Archive(outer.clone())).unwrap();
        assert_eq!(
            inside
                .rows
                .iter()
                .map(|row| row.name.as_str())
                .collect::<Vec<_>>(),
            ["Game", "Other"]
        );
        assert!(inside.rows.iter().all(|row| !row.is_folder()));
        assert_eq!(cache.get(&library.start()).unwrap().rows[0].below, Some(2));
        assert_eq!(
            warnings,
            [format!(
                "{}: 1 member skipped: nested archive member is unsupported by MiSTer Main",
                outer.display()
            )]
        );
        std::fs::remove_dir_all(games).unwrap();
    }

    /// A folder inside an archive that sits past the depth the walk goes
    /// is left out with everything under it, with a warning naming the
    /// archive and the folder, and the archive's other members are still
    /// published beside the games outside it: a condition confined to some
    /// members must not take the archive, let alone the system, down with
    /// it. A folder on the card that deep stays the system's failure it has
    /// always been.
    #[test]
    fn a_folder_past_the_depth_limit_inside_an_archive_is_skipped_with_what_is_under_it() {
        let games = temp("archive-depth-overflow");
        let deep = format!("{}game.d64", "d/".repeat(MAX_DEPTH + 1));
        let archive = games.join("Deep.zip");
        std::fs::write(
            &archive,
            crate::zip::tests_archive(&[deep.as_str(), "shallow.d64"], false),
        )
        .unwrap();
        std::fs::write(games.join("Beside.d64"), b"x").unwrap();
        std::fs::write(
            games.join("gamelist.xml"),
            r#"<gameList>
            <game><path>Deep.zip</path><name>Legacy archive title</name></game>
            </gameList>"#,
        )
        .unwrap();
        let library = Library::open(&system(&games)).unwrap();
        let (direct, _) = library.list(&library.start(), false).unwrap();
        assert!(
            direct.iter().any(|row| row.name == "Legacy archive title"),
            "direct browsing uses the archive-level metadata: {direct:?}"
        );
        let mut warnings = Vec::new();
        let cache = build_system_checked(&library, &mut warnings).unwrap();
        assert_eq!(cache.summary(&library.start()).games, 2);
        let root = cache.get(&library.start()).unwrap();
        assert_eq!(
            root.rows
                .iter()
                .map(|row| (row.name.as_str(), row.below))
                .collect::<Vec<_>>(),
            [("Legacy archive title", None), ("Beside", None)],
            "the sole retained member is published directly with the same legacy metadata as direct browsing"
        );
        assert!(
            cache.get(&Place::Archive(archive.clone())).is_none(),
            "the flattened archive has no reachable virtual folder"
        );
        // The over-deep archive directory and everything below it are
        // omitted even though the shallow retained member is flattened.
        let prefix = |segments: usize| vec!["d"; segments].join("/");
        let folder = |segments: usize| {
            cache.get(&Place::ArchiveDirectory {
                archive: archive.clone(),
                prefix: prefix(segments),
            })
        };
        assert!(folder(MAX_DEPTH - 1).is_none());
        assert!(folder(MAX_DEPTH).is_none());
        assert!(folder(MAX_DEPTH + 1).is_none());
        assert_eq!(
            warnings,
            [format!(
                "{}/{}: skipped: {}",
                archive.display(),
                prefix(MAX_DEPTH),
                crate::browse::member_depth_reason()
            )]
        );

        let folders = temp("folder-depth-overflow");
        let mut deep = folders.clone();
        for _ in 0..=MAX_DEPTH {
            deep.push("d");
        }
        std::fs::create_dir_all(&deep).unwrap();
        std::fs::write(deep.join("game.d64"), b"x").unwrap();
        let library = Library::open(&system(&folders)).unwrap();
        let mut warnings = Vec::new();
        let error = build_system_checked(&library, &mut warnings).unwrap_err();
        assert!(
            error.to_string().contains("maximum folder depth"),
            "{error}"
        );
        assert!(warnings.is_empty(), "{warnings:?}");
        std::fs::remove_dir_all(games).unwrap();
        std::fs::remove_dir_all(folders).unwrap();
    }

    #[test]
    fn a_multi_root_chooser_does_not_consume_a_real_depth_level() {
        let empty = temp("multi-root-boundary-empty");
        let games = temp("multi-root-boundary-games");
        let member = format!("{}Game.d64", "d/".repeat(MAX_DEPTH - 1));
        let archive = games.join("Boundary.zip");
        std::fs::write(
            &archive,
            crate::zip::tests_archive(&[member.as_str()], false),
        )
        .unwrap();
        let mut config = system(&empty);
        config.extra_paths = vec![games.to_string_lossy().into_owned()];
        let library = Library::open(&config).unwrap();

        let (direct, _) = library.list(&Place::Dir(games.clone()), false).unwrap();
        assert_eq!(direct.len(), 1);
        assert!(matches!(direct[0].kind, Kind::Play(_)));

        let cache = build_system(&library);
        let cached = cache.get(&Place::Dir(games.clone())).unwrap();
        assert_eq!(cached.games, 1);
        assert_eq!(cached.rows.len(), 1);
        assert_eq!(cached.rows[0].kind, direct[0].kind);
        assert!(
            cache.get(&Place::Archive(archive)).is_none(),
            "the archive remains flattened at the direct-browsing boundary"
        );

        std::fs::remove_dir_all(empty).unwrap();
        std::fs::remove_dir_all(games).unwrap();
    }

    #[test]
    fn an_archive_containing_only_a_boot_rom_contributes_no_game() {
        let games = temp("archive-only-boot-rom");
        let archive = games.join("Support.zip");
        std::fs::write(&archive, crate::zip::tests_archive(&["boot.rom"], false)).unwrap();
        let mut config = system(&games);
        config.extensions = vec!["rom".into()];
        let library = Library::open(&config).unwrap();

        let (direct, _) = library.list(&library.start(), false).unwrap();
        assert_eq!(direct.len(), 1);
        assert!(matches!(direct[0].kind, Kind::Enter(Place::Archive(_))));

        let cache = build_system(&library);
        assert_eq!(cache.summary(&library.start()).games, 0);
        let root = cache.get(&library.start()).unwrap();
        assert_eq!(root.rows.len(), 1);
        assert_eq!(root.rows[0].below, Some(0));
        assert!(cache.get(&Place::Archive(archive)).is_some());

        std::fs::remove_dir_all(games).unwrap();
    }

    #[test]
    fn manual_match_settings_stay_readable_until_atomic_replacement() {
        let store = temp("manual-match-live-settings");
        std::fs::create_dir_all(store.join("artwork-pack")).unwrap();
        let settings_path = store.join("settings.toml");
        let old = crate::settings::Settings {
            last_played: Some(8),
            ..Default::default()
        };
        old.save(&settings_path).unwrap();
        let before = std::fs::read(&settings_path).unwrap();
        let next = crate::settings::Settings {
            last_played: Some(4),
            ..old.clone()
        };
        let mut staged = prepare_pack_match(
            &store,
            "NES",
            &PackPreparedMap::new(),
            &settings_path,
            &next,
        )
        .unwrap();
        let settings_file = staged.files.last_mut().unwrap();
        settings_file.back_up_previous().unwrap();
        assert_eq!(
            std::fs::read(&settings_path).unwrap(),
            before,
            "the old overlay remains installed while its rollback copy is made"
        );
        assert_eq!(
            crate::settings::Settings::load(&settings_path)
                .unwrap()
                .last_played,
            Some(8),
            "interruption before replacement cannot reset unrelated preferences"
        );
        std::fs::rename(&settings_file.new_path, &settings_file.final_path).unwrap();
        settings_file.installed = true;
        assert_eq!(
            crate::settings::Settings::load(&settings_path)
                .unwrap()
                .last_played,
            Some(4)
        );
        drop(staged);
        assert_eq!(std::fs::read(&settings_path).unwrap(), before);
        std::fs::remove_dir_all(store).unwrap();
    }

    #[test]
    #[cfg(unix)]
    fn failed_manual_match_preserves_an_unreplaced_settings_symlink() {
        let store = temp("manual-match-settings-link");
        std::fs::create_dir_all(store.join("artwork-pack")).unwrap();
        save_pack_state(
            &store,
            "NES",
            &PackSourceState::default(),
            &PackPreparedMap::new(),
        )
        .unwrap();
        let original = store.join("linked-settings.toml");
        let settings_path = store.join("settings.toml");
        crate::settings::Settings::default()
            .save(&original)
            .unwrap();
        std::os::unix::fs::symlink(&original, &settings_path).unwrap();
        let before = std::fs::read(&original).unwrap();
        let staged = prepare_pack_match(
            &store,
            "NES",
            &PackPreparedMap::new(),
            &settings_path,
            &crate::settings::Settings::default(),
        )
        .unwrap();
        std::fs::remove_file(&staged.files.last().unwrap().new_path).unwrap();
        assert!(staged.install().is_err());
        assert_eq!(std::fs::read_link(&settings_path).unwrap(), original);
        assert_eq!(std::fs::read(&settings_path).unwrap(), before);
        std::fs::remove_dir_all(store).unwrap();
    }

    #[test]
    #[cfg(unix)]
    fn failed_index_after_manual_match_restores_the_replaced_settings_symlink() {
        let store = temp("manual-match-replaced-settings-link");
        std::fs::create_dir_all(store.join("artwork-pack")).unwrap();
        save_pack_state(
            &store,
            "NES",
            &PackSourceState::default(),
            &PackPreparedMap::new(),
        )
        .unwrap();
        let original = store.join("linked-settings.toml");
        let settings_path = store.join("settings.toml");
        let old = crate::settings::Settings {
            last_played: Some(8),
            ..Default::default()
        };
        old.save(&original).unwrap();
        let target = PathBuf::from("linked-settings.toml");
        std::os::unix::fs::symlink(&target, &settings_path).unwrap();
        let before = std::fs::read(&original).unwrap();
        let next = crate::settings::Settings {
            last_played: Some(4),
            ..old
        };
        let staged = prepare_pack_match(
            &store,
            "NES",
            &PackPreparedMap::new(),
            &settings_path,
            &next,
        )
        .unwrap()
        .with_index(&store, &Index::default())
        .unwrap();
        // Fail after the new settings have replaced the symlink.
        std::fs::remove_file(&staged.files.last().unwrap().new_path).unwrap();
        assert!(staged.install().is_err());
        assert_eq!(
            std::fs::read_link(&settings_path).unwrap(),
            target,
            "rollback preserves the original relative symlink, not just its contents"
        );
        assert_eq!(std::fs::read(&original).unwrap(), before);
        assert_eq!(std::fs::read(&settings_path).unwrap(), before);
        std::fs::remove_dir_all(store).unwrap();
    }

    #[test]
    fn manual_match_install_failure_restores_settings_and_prepared_presentation() {
        let store = temp("manual-match-rollback");
        std::fs::create_dir_all(store.join("artwork-pack")).unwrap();
        let state = PackSourceState::default();
        let launch = crate::browse::Launch::File(PathBuf::from("/games/Game.nes"));
        let old = PackPreparedMap::from([(
            launch.clone(),
            crate::artwork_pack::PackPresentation {
                name: Some("Old".into()),
                ..Default::default()
            },
        )]);
        save_pack_state(&store, "NES", &state, &old).unwrap();
        let settings_path = store.join("settings.toml");
        crate::settings::Settings::default()
            .save(&settings_path)
            .unwrap();
        let paths = [
            artwork_pack_prepared_path(&store, "NES"),
            artwork_pack_source_path(&store, "NES"),
            settings_path.clone(),
        ];
        let before: Vec<_> = paths
            .iter()
            .map(|path| std::fs::read(path).unwrap())
            .collect();
        let next = PackPreparedMap::from([(
            launch.clone(),
            crate::artwork_pack::PackPresentation {
                name: Some("New".into()),
                ..Default::default()
            },
        )]);
        let mut settings = crate::settings::Settings::default();
        settings.artwork_pack_matches.insert(
            "NES".into(),
            [(
                crate::game_launch_cores::key(&launch),
                crate::artwork_pack::ManualMatch {
                    folder: "NES".into(),
                    name: "new index name".into(),
                },
            )]
            .into(),
        );
        let staged = prepare_pack_match(&store, "NES", &next, &settings_path, &settings).unwrap();
        // Fail the actual final rename after the prepared map was replaced.
        std::fs::remove_file(&staged.files.last().unwrap().new_path).unwrap();
        let error = staged.install().unwrap_err();
        assert!(
            error.to_string().contains("installing the staged cache"),
            "{error}"
        );
        assert_eq!(
            paths
                .iter()
                .map(|path| std::fs::read(path).unwrap())
                .collect::<Vec<_>>(),
            before
        );
        let staged = prepare_pack_match(&store, "NES", &next, &settings_path, &settings).unwrap();
        staged.install().unwrap();
        assert_eq!(
            load_pack_prepared_map(&store, "NES").unwrap().unwrap()[&launch]
                .name
                .as_deref(),
            Some("New")
        );
        assert_eq!(
            crate::settings::Settings::load(&settings_path)
                .unwrap()
                .artwork_pack_matches,
            settings.artwork_pack_matches
        );
        std::fs::remove_dir_all(store).unwrap();
    }

    #[test]
    fn failed_index_install_rolls_back_the_new_rows_and_preserves_the_old_pair() {
        let store = temp("index-install-rollback");
        let old = staged("Test");
        let old_index = Index::new();
        save_system_with_index(&store, CacheKind::Gamelist, "Test", &old.cache, &old_index)
            .unwrap();
        let old_cache_bytes = std::fs::read(system_path(&store, "Test")).unwrap();
        let old_index_bytes = std::fs::read(index_path(&store)).unwrap();
        let mut next = Index::new();
        next.systems.insert(
            "Test".into(),
            Summary {
                games: 8,
                folders: 1,
            },
        );
        let mut changed = staged("Test");
        changed.cache.folders.insert(
            "changed".into(),
            Folder {
                mtime: 0,
                rows: Vec::new(),
                games: 8,
            },
        );
        let prepared = stage_transactional(
            &store,
            CacheKind::Gamelist,
            vec![changed],
            &AtomicBool::new(false),
        )
        .unwrap()
        .unwrap()
        .with_index(&store, &next)
        .unwrap();
        assert_eq!(prepared.caches().len(), 1);
        // Fail the real rename after the rows have already been installed.
        let index_staging = prepared.files.last().unwrap().new_path.clone();
        std::fs::remove_file(index_staging).unwrap();
        let error = prepared.install().unwrap_err();
        assert!(error.to_string().contains("installing the staged cache"));
        assert_eq!(
            std::fs::read(system_path(&store, "Test")).unwrap(),
            old_cache_bytes
        );
        assert_eq!(std::fs::read(index_path(&store)).unwrap(), old_index_bytes);
        assert_eq!(
            std::fs::read_dir(&store).unwrap().count(),
            2,
            "only original live files remain"
        );
        std::fs::remove_dir_all(store).unwrap();
    }

    #[test]
    fn dropping_a_complete_staged_pair_preserves_live_files() {
        let store = temp("cancel-staged-pair");
        let cache = staged("Test");
        let index = Index::new();
        save_system_with_index(&store, CacheKind::Gamelist, "Test", &cache.cache, &index).unwrap();
        let old_cache_bytes = std::fs::read(system_path(&store, "Test")).unwrap();
        let old_index_bytes = std::fs::read(index_path(&store)).unwrap();
        let prepared = stage_transactional(
            &store,
            CacheKind::Gamelist,
            vec![cache],
            &AtomicBool::new(false),
        )
        .unwrap()
        .unwrap()
        .with_index(&store, &index)
        .unwrap();
        drop(prepared);
        assert_eq!(
            std::fs::read(system_path(&store, "Test")).unwrap(),
            old_cache_bytes
        );
        assert_eq!(std::fs::read(index_path(&store)).unwrap(), old_index_bytes);
        assert_eq!(std::fs::read_dir(&store).unwrap().count(), 2);
        std::fs::remove_dir_all(store).unwrap();
    }

    #[test]
    fn cancellation_at_the_final_progress_callback_still_discards_the_cache() {
        let games = temp("cancel-final-progress");
        std::fs::write(games.join("Game.d64"), b"rom").unwrap();
        let library = Library::open(&system(&games)).unwrap();
        let cancelled = AtomicBool::new(false);
        let cache = build_system_controlled(&library, &cancelled, &mut Vec::new(), &mut |_, _| {
            cancelled.store(true, Ordering::Relaxed)
        })
        .unwrap();
        assert!(cache.is_none());
        std::fs::remove_dir_all(games).unwrap();
    }

    #[test]
    fn excessive_depth_is_an_error_instead_of_an_empty_subtree() {
        let games = temp("excessive-depth");
        let library = Library::open(&system(&games)).unwrap();
        let mut cache = SystemCache {
            format: FORMAT,
            folders: BTreeMap::new(),
        };
        let error = walk_controlled(
            &library,
            &library.start(),
            MAX_DEPTH + 1,
            &mut cache,
            &mut Vec::new(),
            &AtomicBool::new(false),
            &mut Vec::new(),
            &mut 0,
            &mut 0,
            &mut |_, _, _, _| {},
        )
        .unwrap_err();
        assert!(error.to_string().contains("maximum folder depth"));
        assert!(cache.folders.is_empty());
        std::fs::remove_dir_all(games).unwrap();
    }

    fn accepted_state(marker: u32) -> PackSourceState {
        PackSourceState {
            accepted: Some(AcceptedSource {
                picture_type: crate::artwork_pack::PictureType::BoxArt,
                docs_root: "/docs".into(),
                language: Some("en".into()),
                signature: None,
                cache_marker: marker,
                health: crate::artwork_pack::ProviderHealth::Ready,
                diagnostics: Vec::new(),
                skipped_entries: 2,
            }),
            declined: None,
        }
    }

    #[test]
    fn typed_preparation_without_a_fingerprint_preserves_box_state_bytes() {
        use crate::artwork_pack::{PictureType, Provider};
        let legacy = accepted_state(9);
        let bytes = [
            1, 1, 5, b'/', b'd', b'o', b'c', b's', 1, 2, b'e', b'n', 0, 9, 0, 0, 2, 0,
        ];
        assert_eq!(
            encode_pack_source(&legacy).unwrap(),
            bytes,
            "Box Art keeps the released source-record bytes"
        );
        assert_eq!(decode_pack_source(&bytes).unwrap(), Some(legacy.clone()));
        let store = temp("typed-pack-state");
        for picture_type in PictureType::ALL {
            let mut state = legacy.clone();
            state.accepted.as_mut().unwrap().picture_type = picture_type;
            save_pack_source_state(&store, "Test", &state).unwrap();
            let restored = load_pack_source_state(&store, "Test").unwrap().unwrap();
            assert_eq!(restored, state);
            let accepted = restored.accepted.unwrap();
            assert!(accepted.signature.is_none());
            let provider = Provider::from_prepared_state(
                "Test",
                Path::new("/docs"),
                Some("en"),
                &accepted,
                PackPreparedMap::new(),
            );
            assert!(provider.configuration_matches(Path::new("/docs"), Some("en"), picture_type));
            assert_eq!(provider.picture_type, picture_type);
            if picture_type != PictureType::BoxArt {
                let mut written = std::fs::read(artwork_pack_source_path(&store, "Test")).unwrap();
                assert_eq!(written_format(&written).unwrap(), PACK_TYPED_SOURCE_FORMAT);
                written.pop();
                std::fs::write(artwork_pack_source_path(&store, "Test"), &written).unwrap();
                assert!(
                    load_pack_source_state(&store, "Test").is_err(),
                    "a missing type in the typed record is corruption, not legacy Box Art"
                );
            }
        }
        std::fs::remove_dir_all(store).unwrap();
    }

    /// The rows, the decision and the prepared presentation of one system
    /// are one result: staged together, installed together, and when the
    /// last of them cannot be installed every earlier one goes back to
    /// what it was. The marker the decision records is the marker the
    /// installed rows read back with, or the next entry would find its
    /// own preparation "changed".
    #[test]
    fn pack_state_is_installed_with_the_rows_and_rolls_back_with_them() {
        let store = temp("pack-state-transaction");
        let rows_path = artwork_pack_system_path(&store, "Test");
        let source_path = artwork_pack_source_path(&store, "Test");
        let prepared_path = artwork_pack_prepared_path(&store, "Test");
        std::fs::create_dir_all(rows_path.parent().unwrap()).unwrap();
        std::fs::write(&rows_path, b"old-rows").unwrap();
        std::fs::write(&source_path, b"old-decision").unwrap();
        std::fs::write(&prepared_path, b"old-prepared").unwrap();
        let cancelled = AtomicBool::new(false);
        let prepared = stage_transactional_with_tag(
            &store,
            CacheKind::ArtworkPack,
            vec![staged("Test")],
            &cancelled,
            "with-state",
        )
        .unwrap()
        .unwrap();
        let marker = prepared.markers()[0];
        let prepared = prepared
            .with_pack_state(
                &store,
                "Test",
                &encode_pack_source(&accepted_state(marker)).unwrap(),
                &encode_pack_prepared(&PackPreparedMap::new()).unwrap(),
            )
            .unwrap();
        assert_eq!(prepared.files.len(), 3);
        assert_eq!(std::fs::read(&rows_path).unwrap(), b"old-rows");
        assert_eq!(std::fs::read(&source_path).unwrap(), b"old-decision");
        assert_eq!(std::fs::read(&prepared_path).unwrap(), b"old-prepared");
        assert!(
            prepared.with_pack_state(&store, "Test", b"", b"").is_err(),
            "one state per system per transaction"
        );

        // Block the last file's backup so the install fails after the rows
        // and the prepared presentation have already gone in.
        let prepared = stage_transactional_with_tag(
            &store,
            CacheKind::ArtworkPack,
            vec![staged("Test")],
            &cancelled,
            "with-state-blocked",
        )
        .unwrap()
        .unwrap()
        .with_pack_state(
            &store,
            "Test",
            &encode_pack_source(&accepted_state(marker)).unwrap(),
            &encode_pack_prepared(&PackPreparedMap::new()).unwrap(),
        )
        .unwrap();
        let blocked = prepared.files[2].backup_path.clone();
        assert_eq!(prepared.files[2].final_path, source_path);
        std::fs::create_dir(&blocked).unwrap();
        let error = prepared.install().unwrap_err();
        assert!(
            error.to_string().contains("backing up the previous cache"),
            "{error}"
        );
        assert_eq!(std::fs::read(&rows_path).unwrap(), b"old-rows");
        assert_eq!(std::fs::read(&source_path).unwrap(), b"old-decision");
        assert_eq!(std::fs::read(&prepared_path).unwrap(), b"old-prepared");
        std::fs::remove_dir(&blocked).unwrap();

        let prepared = stage_transactional_with_tag(
            &store,
            CacheKind::ArtworkPack,
            vec![staged("Test")],
            &cancelled,
            "with-state-installed",
        )
        .unwrap()
        .unwrap();
        let marker = prepared.markers()[0];
        let (_, warnings) = prepared
            .with_pack_state(
                &store,
                "Test",
                &encode_pack_source(&accepted_state(marker)).unwrap(),
                &encode_pack_prepared(&PackPreparedMap::new()).unwrap(),
            )
            .unwrap()
            .install()
            .unwrap();
        assert!(warnings.is_empty());
        let (_, installed) = load_artwork_pack_data_marked(&store, "Test")
            .unwrap()
            .unwrap();
        assert_eq!(
            installed, marker,
            "the marker written down is the marker the rows read back with"
        );
        assert_eq!(crc32fast::hash(&std::fs::read(&rows_path).unwrap()), marker);
        assert_eq!(
            load_pack_source_state(&store, "Test").unwrap().unwrap(),
            accepted_state(marker)
        );
        assert!(load_pack_prepared_map(&store, "Test")
            .unwrap()
            .unwrap()
            .is_empty());
        assert_eq!(
            std::fs::read_dir(rows_path.parent().unwrap())
                .unwrap()
                .count(),
            3,
            "no staging or backup file is left behind"
        );
        std::fs::remove_dir_all(store).ok();
    }

    /// A state file that is not there says nothing, as the other cache
    /// files do. One that does not decode was written under another
    /// version and reads as no state: the consequence is a question or a
    /// preparation, which is visible, rather than rows drawn from a
    /// decision nobody made. One that is there but cannot be read is an
    /// error and not no state: reading it as no state would let a
    /// question or a preparation write over a decision that still exists.
    #[test]
    fn a_stale_state_file_reads_as_no_state_and_an_unreadable_one_is_an_error() {
        let store = temp("pack-state-loading");
        assert!(load_pack_source_state(&store, "Test").unwrap().is_none());
        assert!(load_pack_prepared_map(&store, "Test").unwrap().is_none());
        save_pack_state(&store, "Test", &accepted_state(9), &PackPreparedMap::new()).unwrap();
        assert_eq!(
            load_pack_source_state(&store, "Test").unwrap().unwrap(),
            accepted_state(9)
        );
        // Cut short, as a write that did not finish leaves it: the
        // version at the front is this one, so the decision is not read
        // as never taken; the error names the file.
        let source_path = artwork_pack_source_path(&store, "Test");
        let written = std::fs::read(&source_path).unwrap();
        std::fs::write(&source_path, &written[..written.len() / 2]).unwrap();
        let error = load_pack_source_state(&store, "Test").unwrap_err();
        assert!(
            error
                .to_string()
                .contains("Artwork Pack state is malformed at"),
            "{error}"
        );
        std::fs::write(&source_path, b"").unwrap();
        assert!(
            load_pack_source_state(&store, "Test").is_err(),
            "an empty file has no version to read: not no state"
        );
        let stale = postcard::to_stdvec(&PackSourceFile {
            format: PACK_TYPED_SOURCE_FORMAT + 1,
            state: accepted_state(9),
        })
        .unwrap();
        std::fs::write(&source_path, stale).unwrap();
        assert!(
            load_pack_source_state(&store, "Test").unwrap().is_none(),
            "a state written under another policy is prepared again, not misread"
        );
        std::fs::remove_file(&source_path).unwrap();
        std::fs::create_dir(&source_path).unwrap();
        let error = load_pack_source_state(&store, "Test").unwrap_err();
        assert!(
            error.to_string().contains("reading the Artwork Pack state"),
            "{error}"
        );
        assert!(
            load_pack_prepared_map(&store, "Test").unwrap().is_some(),
            "the other file is read on its own"
        );
        std::fs::remove_dir_all(store).ok();
    }
}
