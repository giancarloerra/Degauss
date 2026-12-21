//! Cross-system discovery from selected-source indexes, never a ROM scan.

use std::collections::{BTreeMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc};

use serde::{Deserialize, Serialize};

use crate::browse::{Kind, Launch, Row};
use crate::error::{DegaussError, Result};
use crate::game_filter::{Criterion, Field};

pub(crate) mod disk;

pub const NAME: &str = "Explore Games";
pub const STATE_ID: &str = "__degauss_explore__";

/// The collection and its original criteria at one level of Explore navigation.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CollectionEdit {
    pub depth: usize,
    pub id: String,
    pub original_query: Query,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Resume {
    pub query: Query,
    pub origin: Option<Box<crate::state::State>>,
    #[serde(default)]
    pub pivots: Vec<(Query, usize)>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub collection_edits: Vec<CollectionEdit>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PlayHistory {
    #[default]
    All,
    Played,
    Unplayed,
}
impl PlayHistory {
    pub const VALUES: [Self; 3] = [Self::All, Self::Played, Self::Unplayed];
    pub fn label(self) -> &'static str {
        match self {
            Self::All => "All games",
            Self::Played => "Played",
            Self::Unplayed => "Unplayed",
        }
    }
    pub fn is_all(&self) -> bool {
        *self == Self::All
    }
    pub fn includes(self, played: bool) -> bool {
        match self {
            Self::All => true,
            Self::Played => played,
            Self::Unplayed => !played,
        }
    }
}
fn read_play_filter<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> std::result::Result<PlayHistory, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Stored {
        Choice(PlayHistory),
        Unplayed(bool),
    }
    Ok(match Stored::deserialize(d)? {
        Stored::Choice(choice) => choice,
        Stored::Unplayed(true) => PlayHistory::Unplayed,
        Stored::Unplayed(false) => PlayHistory::All,
    })
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Query {
    #[serde(
        default,
        alias = "unplayed",
        deserialize_with = "read_play_filter",
        skip_serializing_if = "PlayHistory::is_all"
    )]
    pub play_history: PlayHistory,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub category: Option<String>,
    #[serde(default)]
    pub system: Option<String>,
    #[serde(default)]
    pub decade: Option<Criterion>,
    #[serde(
        default,
        serialize_with = "save_fields",
        deserialize_with = "read_fields"
    )]
    pub fields: [Option<Criterion>; 6],
}

// TOML has no null array elements. Persist only the chosen named criteria.
fn save_fields<S: serde::Serializer>(
    fields: &[Option<Criterion>; 6],
    serializer: S,
) -> std::result::Result<S::Ok, S::Error> {
    let values: BTreeMap<_, _> = Field::ALL
        .into_iter()
        .filter_map(|field| {
            fields[field.index()]
                .as_ref()
                .map(|criterion| (field.label(), criterion))
        })
        .collect();
    values.serialize(serializer)
}

fn read_fields<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> std::result::Result<[Option<Criterion>; 6], D::Error> {
    let values = BTreeMap::<String, Criterion>::deserialize(deserializer)?;
    let mut fields = std::array::from_fn(|_| None);
    for (name, criterion) in values {
        let field = Field::ALL
            .into_iter()
            .find(|field| field.label() == name)
            .ok_or_else(|| serde::de::Error::custom(format!("Unknown Explore field: {name}")))?;
        fields[field.index()] = Some(criterion);
    }
    Ok(fields)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Facet {
    Category,
    System,
    Decade,
    Metadata(Field),
}

impl Facet {
    pub const ALL: [Self; 9] = [
        Self::Category,
        Self::System,
        Self::Decade,
        Self::Metadata(Field::Genre),
        Self::Metadata(Field::Year),
        Self::Metadata(Field::Players),
        Self::Metadata(Field::Language),
        Self::Metadata(Field::Developer),
        Self::Metadata(Field::Publisher),
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Category => "Category",
            Self::System => "System",
            Self::Decade => "Decade",
            Self::Metadata(field) => field.label(),
        }
    }

    fn value(self, entry: &Entry) -> Option<&str> {
        match self {
            Self::Category => Some(&entry.category),
            Self::System => Some(&entry.system),
            Self::Decade => entry.decade.as_deref(),
            Self::Metadata(field) => field.value(&entry.row),
        }
    }
}

fn normalise(text: &str) -> String {
    text.trim().to_lowercase()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Entry {
    #[serde(skip)]
    pub played: bool,
    pub system: String,
    pub system_name: String,
    pub category: String,
    pub row: Row,
    original_name: String,
    search_title: String,
    decade: Option<String>,
    // Played can change while Degauss is closed, including through a copy
    // that was collapsed into this displayed row.
    aliases: Vec<Launch>,
}

impl Entry {
    /// For external discovery only: the original indexed title, never the
    /// display suffix or internal key (both can include storage paths).
    pub(crate) fn guide_title(&self) -> &str {
        &self.original_name
    }

    pub fn key(&self) -> String {
        match &self.row.kind {
            Kind::Up => format!("{}\0up:", self.system),
            Kind::Play(Launch::File(path)) => format!("{}\0f:{}", self.system, path.display()),
            Kind::Play(Launch::AmigaVision { install, title }) => {
                format!("{}\0a:{}|{}", self.system, install.display(), title)
            }
            Kind::Enter(place) => format!("{}\0{}", self.system, place.key()),
        }
    }
}

#[derive(Clone, Default)]
pub struct Catalogue {
    pub played_error: Option<String>,
    /// The authoritative rows were read; saving their optional disk copy failed.
    pub save_error: Option<String>,
    pub entries: Vec<Entry>,
    /// Indexed source, folder and missing-game notices shown in the coverage report.
    pub omitted: Vec<String>,
    /// This load rebuilt the projection rather than returning it unchanged.
    pub rebuilt: bool,
    providers: BTreeMap<String, PreparedPack<[u8; 32]>>,
    pub signatures: BTreeMap<String, String>,
    durable_sources: BTreeMap<String, String>,
    saved_export_sources: Option<BTreeMap<String, String>>,
    disk_ticket: Option<disk::Ticket>,
    descriptors: BTreeMap<String, disk::Descriptors>,
    names: crate::name_display::GameNameDisplay,
    mra_filenames: bool,
    notices: BTreeMap<String, Vec<String>>,
}

impl Catalogue {
    pub(crate) fn provider(&self, system: &str) -> Option<&crate::artwork_pack::Provider> {
        self.providers.get(system).map(|(provider, _)| provider)
    }
    fn matches_inputs(&self, request: &Request, stop: &AtomicBool) -> Result<bool> {
        if self.signatures != request.observations(stop).live {
            return Ok(false);
        }
        for list in self.descriptors.values() {
            if !disk::descriptors_match(list, stop)? {
                return Ok(false);
            }
        }
        Ok(!stop.load(Ordering::Relaxed))
    }

    pub(crate) fn export_sources(&self) -> &BTreeMap<String, String> {
        self.saved_export_sources
            .as_ref()
            .unwrap_or(&self.signatures)
    }
    /// A ranked list assembled by a guide uses real game rows and their owning
    /// systems. Keep the provider's order rather than sorting it alphabetically.
    pub fn ranked_games(rows: impl Iterator<Item = (String, String, String, Row)>) -> Self {
        let entries = rows
            .map(|(system, system_name, category, row)| Entry {
                aliases: Vec::new(),
                played: false,
                system,
                system_name,
                category,
                original_name: row.name.clone(),
                search_title: row.name.to_lowercase().replace(' ', ""),
                decade: Field::Year
                    .value(&row)
                    .and_then(|year| year.parse::<u32>().ok())
                    .map(|y| format!("{}s", y / 10 * 10)),
                row,
            })
            .collect();
        Self {
            entries,
            ..Self::default()
        }
    }
    pub fn present_names(
        &mut self,
        names: crate::name_display::GameNameDisplay,
        mra_filenames: bool,
    ) {
        self.present_names_in_order(names, mra_filenames, true);
        #[cfg(test)]
        if let Some(observe) = disk::PRESENTED_NAMES.take() {
            observe();
        }
    }
    pub fn present_names_in_order(
        &mut self,
        names: crate::name_display::GameNameDisplay,
        mra_filenames: bool,
        alphabetical: bool,
    ) {
        self.names = names;
        self.mra_filenames = mra_filenames;
        let mut groups: BTreeMap<(String, String), Vec<usize>> = BTreeMap::new();
        for (index, entry) in self.entries.iter_mut().enumerate() {
            entry.row.name.clone_from(&entry.original_name);
            let shown = crate::name_display::row_name(&entry.row, names, mra_filenames);
            if shown.as_ref() != entry.row.name {
                entry.row.name = shown.into_owned();
            }
            entry.search_title = entry.row.name.to_lowercase().replace(' ', "");
            groups
                .entry((entry.system.clone(), normalise(&entry.row.name)))
                .or_default()
                .push(index);
        }
        for group in groups.values().filter(|group| group.len() > 1) {
            let filenames: Vec<String> = group
                .iter()
                .map(|index| match &self.entries[*index].row.kind {
                    Kind::Up => self.entries[*index].row.name.clone(),
                    Kind::Play(Launch::File(path)) => path
                        .file_name()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .into_owned(),
                    Kind::Play(Launch::AmigaVision { title, .. }) => title.clone(),
                    Kind::Enter(place) => place.path().display().to_string(),
                })
                .collect();
            for (position, index) in group.iter().enumerate() {
                let entry = &mut self.entries[*index];
                let filename = &filenames[position];
                let label = if filenames.iter().filter(|name| *name == filename).count() > 1 {
                    match &entry.row.kind {
                        Kind::Play(Launch::File(path)) => path.display().to_string(),
                        Kind::Play(Launch::AmigaVision { install, .. }) => {
                            install.display().to_string()
                        }
                        _ => filename.clone(),
                    }
                } else {
                    filename.clone()
                };
                entry.row.name.push_str(" · ");
                entry.row.name.push_str(&label);
            }
        }
        if alphabetical {
            self.entries.sort_by_cached_key(|entry| {
                (
                    normalise(&entry.row.name),
                    entry.system.clone(),
                    entry.key(),
                )
            });
        }
    }
}

#[derive(Debug, Clone)]
pub struct Choice {
    pub criterion: Option<Criterion>,
    pub count: usize,
}

impl Choice {
    pub fn label(&self) -> &str {
        self.criterion.as_ref().map_or("Any", Criterion::label)
    }
}

impl Query {
    pub fn criterion(&self, facet: Facet) -> Option<Criterion> {
        match facet {
            Facet::Category => self.category.as_ref().map(|label| Criterion::Known {
                label: label.clone(),
                key: normalise(label),
            }),
            Facet::System => self.system.as_ref().map(|label| Criterion::Known {
                label: label.clone(),
                key: normalise(label),
            }),
            Facet::Decade => self.decade.clone(),
            Facet::Metadata(field) => self.fields[field.index()].clone(),
        }
    }

    pub fn choose(&mut self, facet: Facet, criterion: Option<Criterion>) {
        match facet {
            Facet::Category => self.category = criterion.map(|value| value.label().to_string()),
            Facet::System => self.system = criterion.map(|value| value.label().to_string()),
            Facet::Decade => self.decade = criterion,
            Facet::Metadata(field) => self.fields[field.index()] = criterion,
        }
    }

    pub fn label(&self, facet: Facet) -> String {
        self.criterion(facet)
            .map_or_else(|| "Any".into(), |value| value.label().into())
    }

    fn matches_except(&self, entry: &Entry, except: Option<Facet>, title: &str) -> bool {
        if !self.play_history.includes(entry.played) {
            return false;
        }
        if !title
            .split_whitespace()
            .all(|word| entry.search_title.contains(word))
        {
            return false;
        }
        if except != Some(Facet::Category)
            && self
                .category
                .as_ref()
                .is_some_and(|value| value != &entry.category)
        {
            return false;
        }
        if except != Some(Facet::System)
            && self
                .system
                .as_ref()
                .is_some_and(|value| value != &entry.system)
        {
            return false;
        }
        Facet::ALL.into_iter().all(|facet| {
            if Some(facet) == except || matches!(facet, Facet::Category | Facet::System) {
                return true;
            }
            let selected = match facet {
                Facet::Decade => self.decade.as_ref(),
                Facet::Metadata(field) => self.fields[field.index()].as_ref(),
                _ => None,
            };
            match selected {
                None => true,
                Some(Criterion::Unknown) => facet.value(entry).is_none(),
                Some(Criterion::Known { key, .. }) => {
                    facet.value(entry).is_some_and(|value| match facet {
                        Facet::Metadata(field) => field.matches_key(value, key),
                        _ => normalise(value) == *key,
                    })
                }
            }
        })
    }

    /// References into the immutable projection: editing criteria never clones games.
    pub fn matching(&self, catalogue: &Catalogue) -> Vec<usize> {
        let title = self.title.to_lowercase();
        catalogue
            .entries
            .iter()
            .enumerate()
            .filter_map(|(at, entry)| self.matches_except(entry, None, &title).then_some(at))
            .collect()
    }

    /// Counts ignore this facet, while retaining every other constraint.
    pub fn choices(&self, catalogue: &Catalogue, facet: Facet) -> Vec<Choice> {
        let mut values: BTreeMap<String, (String, usize)> = BTreeMap::new();
        let mut unknown = 0;
        let mut total = 0;
        let title = self.title.to_lowercase();
        for entry in &catalogue.entries {
            if !self.matches_except(entry, Some(facet), &title) {
                continue;
            }
            total += 1;
            match facet.value(entry) {
                Some(value) => {
                    values
                        .entry(normalise(value))
                        .or_insert((value.to_string(), 0))
                        .1 += 1
                }
                None => unknown += 1,
            }
        }
        let selected = self.criterion(facet);
        if let Some(Criterion::Known { label, key }) = &selected {
            values.entry(key.clone()).or_insert((label.clone(), 0));
        }
        if facet == Facet::Metadata(Field::Players) {
            crate::game_filter::inclusive_player_counts(&mut values);
        }
        let mut choices = vec![Choice {
            criterion: None,
            count: total,
        }];
        choices.extend(values.into_iter().map(|(key, (label, count))| Choice {
            criterion: Some(Criterion::Known { key, label }),
            count,
        }));
        if !matches!(facet, Facet::Category | Facet::System) {
            choices.push(Choice {
                criterion: Some(Criterion::Unknown),
                count: unknown,
            });
        }
        choices
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Collection {
    pub name: String,
    pub query: Query,
}

pub fn collection_name(
    name: &str,
    collections: &BTreeMap<String, Collection>,
    excluding: Option<&str>,
) -> Result<String> {
    let name = name.trim();
    if name.is_empty() || name.chars().count() > 80 || name.chars().any(char::is_control) {
        return Err(DegaussError::unsupported(
            "collection name",
            "use 1 to 80 printable characters",
        ));
    }
    if collections.iter().any(|(id, value)| {
        Some(id.as_str()) != excluding && normalise(&value.name) == normalise(name)
    }) {
        return Err(DegaussError::unsupported(
            "collection name",
            "that name is already used",
        ));
    }
    Ok(name.to_string())
}

pub fn next_collection_id(collections: &BTreeMap<String, Collection>, next: u64) -> (String, u64) {
    (next.max(1)..)
        .map(|id| format!("collection-{id}"))
        .find(|id| !collections.contains_key(id))
        .map(|id| {
            let next = id.trim_start_matches("collection-").parse::<u64>().unwrap() + 1;
            (id, next)
        })
        .unwrap()
}

#[derive(Clone)]
pub struct Source {
    pub id: String,
    pub name: String,
    pub category: String,
    pub config: crate::config::SystemConfig,
    pub pack: Option<PathBuf>,
    pub error: Option<String>,
    pub revision: u64,
}

impl Source {
    fn available_roots(&self) -> Vec<&str> {
        std::iter::once(&self.config.path)
            .chain(&self.config.extra_paths)
            .map(String::as_str)
            .filter(|p| std::path::Path::new(p).is_dir())
            .collect()
    }
    fn storage_available(&self) -> bool {
        std::iter::once(&self.config.path)
            .chain(&self.config.extra_paths)
            .any(|root| std::path::Path::new(root).is_dir())
    }
}

pub struct Request {
    pub cache_dir: PathBuf,
    pub sources: Vec<Source>,
    pub hidden: HashSet<String>,
    pub language: Option<String>,
    pub names: crate::name_display::GameNameDisplay,
    pub mra_filenames: bool,
    #[cfg(test)]
    pub previous: Option<Catalogue>,
}

#[derive(Default)]
struct Observations {
    live: BTreeMap<String, String>,
    durable: BTreeMap<String, String>,
}
impl Observations {
    fn insert(&mut self, id: &str, (live, durable): (String, String)) {
        self.live.insert(id.to_owned(), live);
        self.durable.insert(id.to_owned(), durable);
    }
}
impl Request {
    /// Cache revisions and selected-source/visibility changes invalidate only
    /// affected systems. This does not enumerate or read game directories.
    fn observations(&self, cancelled: &AtomicBool) -> Observations {
        let mut observed = Observations::default();
        for source in self
            .sources
            .iter()
            .take_while(|_| !cancelled.load(Ordering::Relaxed))
        {
            observed.insert(
                &source.id,
                self.observe_source(source, &source.available_roots()),
            );
        }
        observed
    }

    pub(crate) fn source_signature(&self, source: &Source) -> String {
        self.observe_source(source, &source.available_roots()).0
    }

    fn observe_source(&self, source: &Source, available: &[&str]) -> (String, String) {
        let mut paths = vec![crate::cache::system_path(&self.cache_dir, &source.id)];
        if source.pack.is_some() {
            paths = vec![
                crate::cache::artwork_pack_system_path(&self.cache_dir, &source.id),
                crate::cache::artwork_pack_source_path(&self.cache_dir, &source.id),
                crate::cache::artwork_pack_prepared_path(&self.cache_dir, &source.id),
            ];
        }
        let stamps: Vec<_> = paths
            .iter()
            .map(|path| {
                std::fs::metadata(path)
                    .map(|data| (data.len(), data.modified().ok()))
                    .map_err(|error| error.kind())
            })
            .collect();
        let roots: Vec<_> = std::iter::once(&source.config.path)
            .chain(source.config.extra_paths.iter())
            .collect();
        let mut hidden: Vec<_> = self
            .hidden
            .iter()
            .filter(|key| {
                crate::browse::hidden_key_paths(key)
                    .any(|path| roots.iter().any(|root| path.starts_with(root)))
            })
            .collect();
        hidden.sort();
        let with_revision = |revision: u64| {
            let mut signature = format!(
                "{:?}",
                (
                    &source.name,
                    &source.category,
                    &source.pack,
                    &source.error,
                    revision,
                    &self.language,
                    &roots,
                    &hidden,
                    &stamps,
                    available
                )
            );
            // Custom N-Gage catalogues could already have saved firmware as games.
            if source.config.is_ngage() {
                signature.push_str(":ngage-card-images");
            }
            signature
        };
        let durable = with_revision(0);
        let live = if source.revision == 0 {
            durable.clone()
        } else {
            with_revision(source.revision)
        };
        (live, durable)
    }
}

pub enum Event {
    Progress(String),
    Ready(Snapshot),
    Cancelled,
    Failed(String),
}

pub struct Job {
    receiver: mpsc::Receiver<Event>,
    cancelled: Arc<AtomicBool>,
}

impl Job {
    pub fn start(request: Request, shared: SharedCatalogue) -> Result<Self> {
        let (sender, receiver) = mpsc::channel();
        let cancelled = Arc::new(AtomicBool::new(false));
        let flag = Arc::clone(&cancelled);
        std::thread::Builder::new()
            .name("degauss-explore".into())
            .spawn(move || {
                let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    shared.read(request, &flag, |name| {
                        let _ = sender.send(Event::Progress(name));
                    })
                }));
                let event = match result {
                    Ok(Ok(Some(catalogue))) => Event::Ready(catalogue),
                    Ok(Ok(None)) => Event::Cancelled,
                    Ok(Err(error)) => Event::Failed(error.to_string()),
                    Err(_) => Event::Failed("Explore Games worker panicked".into()),
                };
                let _ = sender.send(event);
            })
            .map_err(|error| DegaussError::unsupported("Explore Games", error.to_string()))?;
        Ok(Self {
            receiver,
            cancelled,
        })
    }
    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::Relaxed);
    }
    pub fn try_recv(&self) -> Option<Event> {
        match self.receiver.try_recv() {
            Ok(Event::Ready(_)) if self.cancelled.load(Ordering::Relaxed) => Some(Event::Cancelled),
            Ok(event) => Some(event),
            Err(mpsc::TryRecvError::Empty) => None,
            Err(mpsc::TryRecvError::Disconnected) => Some(Event::Failed(
                "Explore Games worker disconnected without a result".into(),
            )),
        }
    }
}

impl Drop for Job {
    fn drop(&mut self) {
        self.cancel();
    }
}

fn hidden_key(row: &Row) -> String {
    match &row.kind {
        Kind::Up => "up:".into(),
        Kind::Enter(place) => place.key(),
        Kind::Play(Launch::File(path)) => format!("f:{}", path.display()),
        Kind::Play(Launch::AmigaVision { install, title }) => {
            format!("a:{}|{title}", install.display())
        }
    }
}

type PreparedPack<T> = (crate::artwork_pack::Provider, T);
type IndexedSystem<T> = (crate::cache::SystemCache, Option<PreparedPack<T>>);

pub(crate) fn read_source(
    request: &Request,
    source: &Source,
) -> Result<(
    crate::cache::SystemCache,
    Option<crate::artwork_pack::Provider>,
)> {
    let (cache, pack) = read_source_available(request, source, source.storage_available(), |_| ())?;
    Ok((cache, pack.map(|(provider, ())| provider)))
}

fn read_source_available<T>(
    request: &Request,
    source: &Source,
    available: bool,
    identify: impl FnOnce(&[u8]) -> T,
) -> Result<IndexedSystem<T>> {
    if let Some(error) = &source.error {
        return Err(DegaussError::unsupported("selected data source", error));
    }
    if !available {
        return Err(DegaussError::unsupported(
            "indexed storage",
            "game storage is unavailable",
        ));
    }
    let Some(root) = &source.pack else {
        return crate::cache::load_system_checked(&request.cache_dir, &source.id)?
            .map(|cache| (cache.without_support_files(&source.config), None))
            .ok_or_else(|| {
                DegaussError::unsupported(
                    "Gamelist index",
                    "not indexed; rebuild this system list to include it",
                )
            });
    };
    let provider = prepared_provider(request, source, root, identify)?;
    let data = crate::cache::load_artwork_pack_data_checked(&request.cache_dir, &source.id)?
        .ok_or_else(|| DegaussError::unsupported("Artwork Pack index", "not indexed"))?;
    Ok((
        data.cache.without_support_files(&source.config),
        Some(provider),
    ))
}

fn prepared_provider<T>(
    request: &Request,
    source: &Source,
    root: &std::path::Path,
    identify: impl FnOnce(&[u8]) -> T,
) -> Result<PreparedPack<T>> {
    let state = crate::cache::load_pack_source_state(&request.cache_dir, &source.id)?
        .ok_or_else(|| DegaussError::unsupported("Artwork Pack", "not prepared"))?;
    let accepted = state
        .accepted
        .as_ref()
        .filter(|accepted| std::path::Path::new(&accepted.docs_root) == root)
        .ok_or_else(|| {
            DegaussError::unsupported("Artwork Pack", "selected source is not prepared")
        })?;
    if !accepted.health.usable() {
        return Err(DegaussError::unsupported(
            "Artwork Pack",
            "selected source is unusable",
        ));
    }
    let (prepared, identity) =
        crate::cache::load_pack_prepared_map_with(&request.cache_dir, &source.id, identify)?
            .ok_or_else(|| {
                DegaussError::unsupported("Artwork Pack", "prepared metadata is missing")
            })?;
    let language = state
        .declined
        .as_ref()
        .filter(|declined| declined.language == request.language && declined.signature.is_some())
        .map_or(accepted.language.as_deref(), |_| {
            request.language.as_deref()
        });
    Ok((
        crate::artwork_pack::Provider::from_prepared_state(
            &source.id, root, language, accepted, prepared,
        ),
        identity,
    ))
}

/// Match the full indexed name and launch identity within its owning system.
/// Folder locations do not make copies into different games. ROM contents are
/// never read here; region/revision filenames and MGL core/file choices remain
/// part of the identity regardless of the current title-display setting.
#[cfg(test)]
fn deduplicate(
    entries: Vec<Entry>,
    cancelled: &AtomicBool,
    notices: &mut Vec<String>,
    offline_roots: &[PathBuf],
) -> Result<Option<Vec<Entry>>> {
    deduplicate_indexed(
        entries,
        cancelled,
        notices,
        offline_roots,
        &mut Default::default(),
    )
}

fn deduplicate_indexed(
    mut entries: Vec<Entry>,
    cancelled: &AtomicBool,
    notices: &mut Vec<String>,
    offline_roots: &[PathBuf],
    descriptors: &mut disk::Descriptors,
) -> Result<Option<Vec<Entry>>> {
    entries.sort_by_cached_key(|entry| match &entry.row.kind {
        Kind::Play(Launch::File(path)) => (
            offline_roots.iter().any(|root| path.starts_with(root)),
            path.components().count(),
            entry.key(),
        ),
        Kind::Play(Launch::AmigaVision { install, .. }) => (
            offline_roots.iter().any(|root| install.starts_with(root)),
            0,
            entry.key(),
        ),
        _ => (false, 0, entry.key()),
    });
    let mut identities = std::collections::HashMap::new();
    let mut games: Vec<Entry> = Vec::with_capacity(entries.len());
    for entry in entries {
        if cancelled.load(Ordering::Relaxed) {
            return Ok(None);
        }
        let launch = match &entry.row.kind {
            Kind::Up => continue,
            Kind::Play(Launch::File(path)) => {
                if let Some((_, member)) = crate::zip::split_member_path(path) {
                    format!(
                        "file:{}",
                        std::path::Path::new(&member)
                            .file_name()
                            .unwrap_or_default()
                            .to_string_lossy()
                            .to_lowercase()
                    )
                } else if path
                    .extension()
                    .is_some_and(|extension| extension.eq_ignore_ascii_case("mgl"))
                {
                    let text = match disk::descriptor(path) {
                        Ok((text, hash)) => {
                            descriptors.insert(path.clone(), Some(hash));
                            text
                        }
                        Err(DegaussError::Io { source, .. })
                            if source.kind() == std::io::ErrorKind::NotFound =>
                        {
                            descriptors.insert(path.clone(), None);
                            notices.push(format!(
                                "{}: missing indexed game {}: {source}",
                                entry.system_name,
                                path.display()
                            ));
                            continue;
                        }
                        Err(error) => return Err(error),
                    };
                    let reference =
                        crate::favorites::descriptor_reference_text(path, "Explore MGL", &text)?;
                    let files: Vec<_> = reference
                        .files
                        .iter()
                        .map(|file| {
                            std::path::Path::new(file)
                                .file_name()
                                .unwrap_or_default()
                                .to_string_lossy()
                                .to_lowercase()
                        })
                        .collect();
                    format!(
                        "mgl:{:?}",
                        (
                            reference.rbf.map(|core| normalise(&core)),
                            reference.setname,
                            reference.same_dir,
                            files
                        )
                    )
                } else {
                    format!(
                        "file:{}",
                        path.file_name()
                            .unwrap_or_default()
                            .to_string_lossy()
                            .to_lowercase()
                    )
                }
            }
            Kind::Play(Launch::AmigaVision { title, .. }) => format!("amiga:{title}"),
            Kind::Enter(place) => place.key(),
        };
        match identities.entry((
            entry.system.clone(),
            normalise(&entry.original_name),
            launch,
        )) {
            std::collections::hash_map::Entry::Vacant(slot) => {
                slot.insert(games.len());
                games.push(entry);
            }
            std::collections::hash_map::Entry::Occupied(slot) => {
                let kept = &mut games[*slot.get()];
                kept.played |= entry.played;
                if let Kind::Play(alias) = entry.row.kind {
                    if !matches!(&kept.row.kind,Kind::Play(main) if main==&alias) {
                        kept.aliases.push(alias);
                    }
                }
            }
        }
    }
    Ok(Some(games))
}

#[cfg(test)]
fn load(
    mut request: Request,
    cancelled: &AtomicBool,
    progress: impl FnMut(String),
) -> Result<Option<Catalogue>> {
    let observed = request.observations(cancelled);
    let mut previous = request.previous.take().map(Arc::new);
    load_indexed(&request, observed, cancelled, progress, &mut previous)
}

/// One immutable view of all indexed games, shared by the native browser, web
/// and guides. A reader may keep its current selection while a new view is built.
#[derive(Clone, Default)]
pub struct SharedCatalogue(Arc<std::sync::Mutex<Option<Arc<Catalogue>>>>);

pub struct Snapshot {
    pub data: Arc<Catalogue>,
    pub rebuilt: bool,
}
impl std::ops::Deref for Snapshot {
    type Target = Catalogue;
    fn deref(&self) -> &Catalogue {
        &self.data
    }
}
impl SharedCatalogue {
    /// Game Information can reuse a current Explore/AI row without opening the
    /// entire system index again. The full description still comes from its source.
    pub(crate) fn cached_game(
        &self,
        request: &Request,
        source: &Source,
        launch: &Launch,
    ) -> Option<(Row, Option<crate::artwork_pack::Provider>)> {
        let catalogue = Arc::clone(self.0.try_lock().ok()?.as_ref()?);
        let ticket = catalogue.disk_ticket?;
        let signature = catalogue.signatures.get(&source.id)?;
        let entry = catalogue.entries.iter().find(|e| {
            e.system == source.id && matches!(&e.row.kind, Kind::Play(target) if target == launch)
        })?;
        let provider = if source.pack.is_some() {
            Some(catalogue.provider(&source.id)?.clone())
        } else {
            None
        };
        let mut row = entry.row.clone();
        row.name.clone_from(&entry.original_name);
        #[cfg(test)]
        if let Some(observe) = disk::PREPARED_GAME.take() {
            observe();
        }
        if signature != &request.source_signature(source)
            || !disk::current(&request.cache_dir, &ticket).is_ok_and(|current| current)
        {
            return None;
        }
        Some((row, provider))
    }
    /// Called on workers only. Concurrent first reads coalesce; waiting never
    /// blocks the native UI and remains cancellable when a browser disconnects.
    pub fn read(
        &self,
        request: Request,
        cancelled: &AtomicBool,
        progress: impl FnMut(String),
    ) -> Result<Option<Snapshot>> {
        self.read_observed(request, cancelled, progress, || {}, || {})
    }
    fn read_observed(
        &self,
        request: Request,
        cancelled: &AtomicBool,
        mut progress: impl FnMut(String),
        before_reserving: impl FnOnce(),
        before_verification: impl FnOnce(),
    ) -> Result<Option<Snapshot>> {
        let mut slot = loop {
            if cancelled.load(Ordering::Relaxed) {
                return Ok(None);
            }
            match self.0.try_lock() {
                Ok(guard) => break guard,
                Err(std::sync::TryLockError::WouldBlock) => {
                    std::thread::sleep(std::time::Duration::from_millis(40))
                }
                Err(std::sync::TryLockError::Poisoned(poison)) => {
                    // A failed worker reported its panic. Only successful scans publish.
                    self.0.clear_poison();
                    break poison.into_inner();
                }
            }
        };
        let mut observed = request.observations(cancelled);
        if cancelled.load(Ordering::Relaxed) {
            return Ok(None);
        }
        // Normal gameplay exits this process. Only retry the ledger here when
        // the previous projection actually reported a read failure.
        let repaired = slot.as_ref().is_some_and(|c| c.played_error.is_some())
            && crate::history::Played::load(&request.cache_dir.with_file_name("last-played.toml"))
                .is_ok();
        let needs_first_save =
            slot.as_ref().is_some_and(|c| c.disk_ticket.is_none()) && request.cache_dir.is_dir();
        let mut candidate = slot
            .as_ref()
            .filter(|c| !repaired && c.signatures == observed.live)
            .cloned();
        let ready = !needs_first_save && candidate.as_ref().is_some_and(|c| c.save_error.is_none());
        let mut reobserve = false;
        if let Some(c) = candidate.as_mut().filter(|c| {
            ready && (c.names != request.names || c.mra_filenames != request.mra_filenames)
        }) {
            let c = Arc::make_mut(c);
            c.rebuilt = false;
            c.present_names(request.names, request.mra_filenames);
            reobserve = true;
        }
        let mut shortcut_changes = Vec::new();
        if let Some(previous) = slot.as_ref().filter(|_| !repaired) {
            for (id, descriptors) in &previous.descriptors {
                let checked = if observed.live.contains_key(id)
                    && previous.signatures.get(id) == observed.live.get(id)
                {
                    reobserve = true;
                    disk::descriptors_match(descriptors, cancelled)
                } else {
                    Ok(false)
                };
                if !matches!(&checked, Ok(true)) {
                    shortcut_changes.push((id.clone(), checked));
                }
                if cancelled.load(Ordering::Relaxed) {
                    return Ok(None);
                }
            }
        }
        if reobserve {
            observed = request.observations(cancelled);
        }
        // A source publication can happen during shortcut checks or naming.
        // Only accept the prepared rows (or a shortcut error) for a current ticket.
        let mut coordination_error = None;
        let superseded = if let Some(ticket) = slot.as_ref().and_then(|c| c.disk_ticket.as_ref()) {
            match disk::current(&request.cache_dir, ticket) {
                Ok(current) => !current,
                Err(error) => {
                    coordination_error = Some(error);
                    true
                }
            }
        } else {
            false
        };
        if cancelled.load(Ordering::Relaxed) {
            return Ok(None);
        }
        if superseded {
            candidate = None;
        } else {
            for (id, checked) in shortcut_changes {
                if observed.live.contains_key(&id)
                    && slot.as_ref().and_then(|c| c.signatures.get(&id)) == observed.live.get(&id)
                    && !checked?
                {
                    observed.live.remove(&id);
                }
            }
            candidate = candidate.filter(|c| c.signatures == observed.live);
            if let Some(data) = candidate.take_if(|_| ready) {
                *slot = Some(Arc::clone(&data));
                return Ok(Some(Snapshot {
                    data,
                    rebuilt: false,
                }));
            }
        }
        let unchanged = candidate
            .filter(|c| c.names == request.names && c.mra_filenames == request.mra_filenames);
        if slot.is_none() && !cancelled.load(Ordering::Relaxed) {
            match disk::open(&request, &observed, cancelled) {
                Ok(Some(data)) => {
                    let data = Arc::new(data);
                    *slot = Some(Arc::clone(&data));
                    return Ok(Some(Snapshot {
                        data,
                        rebuilt: false,
                    }));
                }
                Ok(None) => {}
                Err(error) if disk::is_coordination_error(&request.cache_dir, &error) => {
                    coordination_error = Some(error);
                }
                Err(error) => return Err(error),
            }
        }
        if cancelled.load(Ordering::Relaxed) {
            return Ok(None);
        }
        // Reserve before reading the sources. Publications clear this ticket
        // before modifying any index. No library lock is held during the read.
        let needs_file = slot
            .as_ref()
            .is_none_or(|c| c.signatures != observed.live || c.save_error.is_some())
            || needs_first_save
            || repaired
            || superseded;
        let pending = if let Some(error) = coordination_error {
            // Never trust saved rows without their publication identity.
            // The normal warning path still reports why only real indexes were used.
            Some(Err(error))
        } else if needs_file && request.cache_dir.is_dir() {
            before_reserving();
            match disk::Pending::begin(&request.cache_dir, cancelled).transpose() {
                Some(result) => Some(result),
                None => return Ok(None),
            }
        } else {
            None
        };
        // A source may commit after the fast-path check and before reservation.
        // Only carry old rows into a write for their own source generation.
        let reusable = match (&pending, slot.as_deref()) {
            (Some(Ok(p)), Some(c)) => c.disk_ticket == Some(p.ticket),
            (Some(Err(_)), _) => false,
            _ => true,
        };
        // Keep the published Arc until the new read succeeds, also on cancel.
        let (mut data, mut rebuilt) = if let Some(current) = unchanged.filter(|_| reusable) {
            // Retry the optional write from the same real rows, without another index pass.
            (current, false)
        } else {
            let mut previous = if repaired || superseded || !reusable {
                None
            } else {
                slot.clone()
            };
            let Some(data) =
                load_indexed(&request, observed, cancelled, &mut progress, &mut previous)?
            else {
                return Ok(None);
            };
            let rebuilt = data.rebuilt;
            (Arc::new(data), rebuilt)
        };
        if let Some(pending) = pending {
            let changed = || {
                DegaussError::unsupported(
                    "shared games cache",
                    "the library changed while it was being read; open it again",
                )
            };
            if cancelled.load(Ordering::Relaxed) {
                return Ok(None);
            }
            // A transient source read is not a complete observation to persist.
            let complete_rows = |rows: &Catalogue| {
                rows.played_error.is_none() && rows.signatures.len() == request.sources.len()
            };
            let complete = complete_rows(&data);
            if complete {
                before_verification();
                if cancelled.load(Ordering::Relaxed) {
                    return Ok(None);
                }
            }
            let mut validation = None;
            let (ticket, outcome) = match pending {
                Ok(mut p) => {
                    let result = if complete {
                        p.publish(&data, &data.durable_sources, cancelled, || {
                            let inputs = data.matches_inputs(&request, cancelled);
                            let current = matches!(&inputs, Ok(true));
                            validation = Some(inputs);
                            current
                        })
                    } else {
                        // Incomplete rows are not saved, but must still be invalidated in RAM.
                        disk::current(&request.cache_dir, &p.ticket)
                    };
                    (Some(p.ticket), result)
                }
                Err(e) => (None, Err(e)),
            };
            if cancelled.load(Ordering::Relaxed) {
                return Ok(None);
            }
            // A full card can prevent staging before any input check. Check the
            // authoritative result before presenting it in that case as well.
            if complete && (validation.is_some() || !matches!(&outcome, Ok(false))) {
                let current =
                    validation.unwrap_or_else(|| data.matches_inputs(&request, cancelled))?;
                if cancelled.load(Ordering::Relaxed) {
                    return Ok(None);
                }
                if !current {
                    return Err(changed());
                }
            }
            let (ticket, write) = match (ticket, outcome) {
                (ticket, Ok(true)) => (ticket, Ok(())),
                (_, Ok(false)) => return Err(changed()),
                (None, Err(e)) => (None, Err(e)),
                (Some(ticket), Err(e)) => match disk::current(&request.cache_dir, &ticket) {
                    Ok(true) => (Some(ticket), Err(e)),
                    Ok(false) => return Err(changed()),
                    Err(check) => {
                        // A failed verification is not a confirmed newer generation.
                        // A cold read already used the real indexes. If a previous
                        // snapshot could have contributed rows, reread without it.
                        if slot.is_some() {
                            let now = request.observations(cancelled);
                            let Some(fresh) =
                                load_indexed(&request, now, cancelled, &mut progress, &mut None)?
                            else {
                                return Ok(None);
                            };
                            if complete_rows(&fresh)
                                && !fresh.matches_inputs(&request, cancelled)?
                            {
                                if cancelled.load(Ordering::Relaxed) {
                                    return Ok(None);
                                }
                                return Err(changed());
                            }
                            data = Arc::new(fresh);
                            rebuilt = true;
                        }
                        if e.to_string() != check.to_string() {
                            crate::note(&format!("search cache write failed: {e}"));
                        }
                        (None, Err(check))
                    }
                },
            };
            // Reading the real rows and saving an acceleration file have
            // independent outcomes. Never substitute old rows or report a
            // successful write when the card was read-only or out of space.
            let warning = write.err().map(|e| {
                let cause = match &e {
                    DegaussError::Io { source, .. } => source.to_string(),
                    DegaussError::Malformed { what, detail, .. } => format!("{what}: {detail}"),
                    other => other.to_string(),
                };
                let message =
                    format!("Search list not saved: {cause}. Indexed games are still available.");
                if data.save_error.as_ref() != Some(&message) {
                    crate::note(&format!("search cache not saved: {e}"));
                }
                message
            });
            if data.disk_ticket != ticket || data.save_error != warning {
                let updated = Arc::make_mut(&mut data);
                updated.disk_ticket = ticket;
                updated.save_error = warning;
            }
        }
        if cancelled.load(Ordering::Relaxed) {
            return Ok(None);
        }
        *slot = Some(Arc::clone(&data));
        Ok(Some(Snapshot { data, rebuilt }))
    }
}

fn load_indexed(
    request: &Request,
    mut observed: Observations,
    cancelled: &AtomicBool,
    mut progress: impl FnMut(String),
    held: &mut Option<Arc<Catalogue>>,
) -> Result<Option<Catalogue>> {
    if cancelled.load(Ordering::Relaxed) {
        return Ok(None);
    }
    if held
        .as_ref()
        .is_some_and(|previous| previous.signatures == observed.live)
    {
        let mut previous = Arc::unwrap_or_clone(held.take().expect("unchanged projection"));
        previous.rebuilt = false;
        if previous.names != request.names || previous.mra_filenames != request.mra_filenames {
            previous.present_names(request.names, request.mra_filenames);
        }
        return Ok(Some(previous));
    }
    let played =
        crate::history::Played::load(&request.cache_dir.with_file_name("last-played.toml"));
    let mut catalogue = Catalogue {
        played_error: played.as_ref().err().map(ToString::to_string),
        rebuilt: true,
        ..Default::default()
    };
    let mut reuse = HashSet::new();
    for source in &request.sources {
        if cancelled.load(Ordering::Relaxed) {
            return Ok(None);
        }
        progress(source.name.clone());
        if held
            .as_ref()
            .is_some_and(|last| last.signatures.get(&source.id) == observed.live.get(&source.id))
            && observed.live.contains_key(&source.id)
        {
            reuse.insert(source.id.as_str());
            continue;
        }
        let mut notices = Vec::new();
        let mut entries = Vec::new();
        // Keep the root state observed at the actual read, including when a
        // drive connects or disconnects between the stamp and the worker.
        let available = source.available_roots();
        observed.insert(&source.id, request.observe_source(source, &available));
        let (cache, provider) =
            match read_source_available(request, source, !available.is_empty(), disk::content_id) {
                Ok(data) => data,
                Err(error) => {
                    // A failed read is not an observation of this index's contents.
                    // Leave just its stamp unpublished so the next reader retries it.
                    if matches!(error, DegaussError::Io { .. }) {
                        observed.live.remove(&source.id);
                        observed.durable.remove(&source.id);
                    }
                    let notice = match error {
                        DegaussError::Unsupported {
                            what: "Gamelist index",
                            detail,
                        } => format!("{}: Game list {detail}", source.name),
                        error => format!("{}: {error}", source.name),
                    };
                    catalogue.notices.insert(source.id.clone(), vec![notice]);
                    continue;
                }
            };
        let mut offline_roots = Vec::new();
        let mut pending = vec![crate::browse::start_for(&source.config)];
        let mut visited = HashSet::new();
        while let Some(place) = pending.pop() {
            if cancelled.load(Ordering::Relaxed) {
                return Ok(None);
            }
            if !visited.insert(place.key()) {
                continue;
            }
            let Some(folder) = cache.get(&place) else {
                notices.push(format!(
                    "{}: indexed folder unavailable: {}",
                    source.name,
                    place.path().display()
                ));
                continue;
            };
            let mut rows = folder.rows.clone();
            if let Some((provider, _)) = &provider {
                provider.apply_prepared(&mut rows);
            }
            for mut row in rows {
                if cancelled.load(Ordering::Relaxed) {
                    return Ok(None);
                }
                if request.hidden.contains(&hidden_key(&row)) {
                    continue;
                }
                match &row.kind {
                    Kind::Up => {}
                    Kind::Enter(child) => {
                        if place == crate::browse::Place::Roots
                            && !available
                                .iter()
                                .any(|p| std::path::Path::new(p) == child.path())
                        {
                            offline_roots.push(child.path().to_owned());
                        }
                        pending.push(child.clone());
                    }
                    Kind::Play(_) => {
                        // Descriptions are read on demand by the common information worker.
                        row.details.desc.clear();
                        let decade = Field::Year
                            .value(&row)
                            .and_then(|year| year.parse::<u32>().ok())
                            .map(|year| format!("{}s", year / 10 * 10));
                        let search_title = request
                            .names
                            .apply(&row.name)
                            .to_lowercase()
                            .replace(' ', "");
                        let entry = Entry {
                            aliases: Vec::new(),
                            played: played.as_ref().is_ok_and(|marks| matches!(&row.kind, Kind::Play(launch) if marks.contains(&source.id, launch))),
                            system: source.id.clone(),
                            system_name: source.name.clone(),
                            category: source.category.clone(),
                            original_name: row.name.clone(),
                            row,
                            decade,
                            search_title,
                        };
                        entries.push(entry);
                    }
                }
            }
        }
        progress(format!("{}: checking duplicate references", source.name));
        let mut descriptors = disk::Descriptors::new();
        let Some(entries) = deduplicate_indexed(
            entries,
            cancelled,
            &mut notices,
            &offline_roots,
            &mut descriptors,
        )?
        else {
            return Ok(None);
        };
        if !descriptors.is_empty() {
            catalogue.descriptors.insert(source.id.clone(), descriptors);
        }
        catalogue.entries.extend(entries);
        if let Some(provider) = provider {
            catalogue.providers.insert(source.id.clone(), provider);
        }
        catalogue.notices.insert(source.id.clone(), notices);
    }
    // No callbacks or fallible reads after this point. A cancelled or failed
    // refresh above leaves the last snapshot intact for other readers.
    if cancelled.load(Ordering::Relaxed) {
        return Ok(None);
    }
    if let Some(previous) = held.take().filter(|_| !reuse.is_empty()) {
        match Arc::try_unwrap(previous) {
            Ok(last) => {
                catalogue.descriptors.extend(
                    last.descriptors
                        .into_iter()
                        .filter(|(id, _)| reuse.contains(id.as_str())),
                );
                catalogue.entries.extend(
                    last.entries
                        .into_iter()
                        .filter(|e| reuse.contains(e.system.as_str())),
                );
                catalogue.providers.extend(
                    last.providers
                        .into_iter()
                        .filter(|(id, _)| reuse.contains(id.as_str())),
                );
                catalogue.notices.extend(
                    last.notices
                        .into_iter()
                        .filter(|(id, _)| reuse.contains(id.as_str())),
                );
            }
            Err(last) => {
                catalogue.descriptors.extend(
                    last.descriptors
                        .iter()
                        .filter(|(id, _)| reuse.contains(id.as_str()))
                        .map(|(id, m)| (id.clone(), m.clone())),
                );
                catalogue.entries.extend(
                    last.entries
                        .iter()
                        .filter(|e| reuse.contains(e.system.as_str()))
                        .cloned(),
                );
                catalogue.providers.extend(
                    last.providers
                        .iter()
                        .filter(|(id, _)| reuse.contains(id.as_str()))
                        .map(|(k, v)| (k.clone(), v.clone())),
                );
                catalogue.notices.extend(
                    last.notices
                        .iter()
                        .filter(|(id, _)| reuse.contains(id.as_str()))
                        .map(|(k, v)| (k.clone(), v.clone())),
                );
            }
        }
    }
    catalogue.signatures = observed.live;
    catalogue.durable_sources = observed.durable;
    catalogue.omitted = catalogue.notices.values().flatten().cloned().collect();
    catalogue.present_names(request.names, request.mra_filenames);
    Ok(Some(catalogue))
}

#[cfg(test)]
mod tests {
    mod disk_cases {
        include!("explore/disk_tests.rs");
    }
    use super::*;

    fn entry(system: &str, title: &str, genre: Option<&str>, developer: &str, year: &str) -> Entry {
        Entry {
            aliases: Vec::new(),
            played: false,
            system: system.into(),
            system_name: system.into(),
            category: "Console".into(),
            original_name: title.into(),
            search_title: title.to_lowercase().replace(' ', ""),
            decade: year
                .get(..4)
                .and_then(|year| year.parse::<u32>().ok())
                .map(|year| format!("{}s", year / 10 * 10)),
            row: Row {
                name: title.into(),
                sort_key: title.into(),
                kind: Kind::Play(Launch::File(PathBuf::from(format!("/{system}/{title}")))),
                cover: None,
                genre: genre.map(str::to_string),
                favorite: false,
                below: None,
                details: crate::browse::Details {
                    developer: developer.into(),
                    released: year.into(),
                    ..Default::default()
                },
            },
        }
    }

    #[test]
    fn amiga_and_folder_variant_captions_never_expose_internal_keys() {
        let mut catalogue = Catalogue::default();
        for title in ["Game (AGA)", "Game (ECS)"] {
            let mut game = entry("Amiga", title, None, "", "");
            game.row.kind = Kind::Play(Launch::AmigaVision {
                install: PathBuf::from("/Amiga/install"),
                title: title.into(),
            });
            catalogue.entries.push(game);
        }
        for (title, path) in [("Folder (A)", "/A"), ("Folder (B)", "/B")] {
            let mut folder = entry("Folders", title, None, "", "");
            folder.row.kind = Kind::Enter(crate::browse::Place::Dir(PathBuf::from(path)));
            catalogue.entries.push(folder);
        }
        for install in ["/Amiga/First", "/Amiga/Second"] {
            let mut game = entry("Amiga", "Same game", None, "", "");
            game.row.kind = Kind::Play(Launch::AmigaVision {
                install: PathBuf::from(install),
                title: "Same game".into(),
            });
            catalogue.entries.push(game);
        }
        let identities: HashSet<_> = catalogue.entries.iter().map(Entry::key).collect();
        catalogue.present_names(
            crate::name_display::GameNameDisplay::RemoveParentheses,
            false,
        );
        let captions: HashSet<_> = catalogue
            .entries
            .iter()
            .map(|entry| entry.row.name.as_str())
            .collect();
        assert_eq!(
            captions,
            HashSet::from([
                "Game · Game (AGA)",
                "Game · Game (ECS)",
                "Folder · /A",
                "Folder · /B",
                "Same game · /Amiga/First",
                "Same game · /Amiga/Second"
            ])
        );
        assert!(captions.iter().all(|name| !name.contains('\0')));
        assert_eq!(
            identities,
            catalogue.entries.iter().map(Entry::key).collect()
        );
        catalogue.present_names(crate::name_display::GameNameDisplay::Full, false);
        assert!(catalogue
            .entries
            .iter()
            .filter(|entry| entry.original_name != "Same game")
            .all(|entry| entry.row.name == entry.original_name));
        // Full titles still need a qualifier when distinct installations
        // genuinely share a title; switching modes must not collapse them.
        assert_eq!(
            catalogue
                .entries
                .iter()
                .filter(|entry| entry.original_name == "Same game")
                .map(|entry| entry.row.name.as_str())
                .collect::<HashSet<_>>(),
            HashSet::from(["Same game · /Amiga/First", "Same game · /Amiga/Second"])
        );
    }

    #[test]
    fn variant_qualifiers_do_not_change_title_search_results() {
        let mut catalogue = Catalogue::default();
        for path in [
            "/media/fat/games/NES/First/Same Game.nes",
            "/media/usb0/games/NES/Second/Same Game.nes",
        ] {
            let mut game = entry("NES", "Same Game", None, "", "");
            game.row.kind = Kind::Play(Launch::File(PathBuf::from(path)));
            catalogue.entries.push(game);
        }
        catalogue
            .entries
            .push(entry("NES", "NES Adventure", None, "", ""));
        let identities: HashSet<_> = catalogue.entries.iter().map(Entry::key).collect();
        for names in [
            crate::name_display::GameNameDisplay::Full,
            crate::name_display::GameNameDisplay::RemoveParenthesesAndBrackets,
        ] {
            catalogue.present_names(names, false);
            let variants: Vec<_> = catalogue
                .entries
                .iter()
                .filter(|entry| entry.original_name == "Same Game")
                .collect();
            assert_ne!(variants[0].row.name, variants[1].row.name);
            for game in variants {
                assert!(Query::default().matches_except(game, None, "same game"));
                for path_word in ["fat", "usb", "games", "nes", "first", "second"] {
                    assert!(
                        !Query::default().matches_except(game, None, path_word),
                        "a distinguishing path is not part of the title query"
                    );
                }
            }
            let title = catalogue
                .entries
                .iter()
                .find(|entry| entry.original_name == "NES Adventure")
                .unwrap();
            assert!(Query::default().matches_except(title, None, "nes"));
            assert_eq!(
                identities,
                catalogue.entries.iter().map(Entry::key).collect()
            );
        }
    }

    #[test]
    fn identical_copies_collapse_but_real_variants_and_system_owners_remain() {
        let root = duplicate_fixture("copies");
        let mut entries = Vec::new();
        for (folder, bytes) in [
            ("Original", b"game".as_slice()),
            ("Copy", b"game".as_slice()),
            ("Japan", b"variant".as_slice()),
        ] {
            std::fs::create_dir(root.path().join(folder)).unwrap();
            let name = if folder == "Japan" {
                "Game (Japan).nes"
            } else {
                "Game.nes"
            };
            let path = root.path().join(folder).join(name);
            std::fs::write(&path, bytes).unwrap();
            let mut row = entry("NES", "Same metadata title", None, "", "");
            row.row.kind = Kind::Play(Launch::File(path));
            entries.push(row);
        }
        let mut other = entries[0].clone();
        other.system = "Other".into();
        entries.push(other);
        let mut catalogue = Catalogue {
            entries: deduplicate(entries, &AtomicBool::new(false), &mut Vec::new(), &[])
                .unwrap()
                .unwrap(),
            ..Default::default()
        };
        assert_eq!(
            catalogue.entries.len(),
            3,
            "only identical copies belonging to the same system collapse"
        );
        let paths = catalogue
            .entries
            .iter()
            .map(Entry::key)
            .collect::<HashSet<_>>();
        catalogue.present_names(
            crate::name_display::GameNameDisplay::RemoveParenthesesAndBrackets,
            false,
        );
        let nes = catalogue
            .entries
            .iter()
            .filter(|entry| entry.system == "NES")
            .collect::<Vec<_>>();
        assert_ne!(
            nes[0].row.name, nes[1].row.name,
            "distinct variant filenames with one metadata title have distinct captions"
        );
        assert_eq!(
            catalogue
                .entries
                .iter()
                .map(Entry::key)
                .collect::<HashSet<_>>(),
            paths,
            "presentation never changes launch identity"
        );
        assert!(deduplicate(
            catalogue.entries,
            &AtomicBool::new(true),
            &mut Vec::new(),
            &[]
        )
        .unwrap()
        .is_none());
    }

    #[cfg(unix)]
    #[test]
    fn matching_launch_names_collapse_across_folders_without_reading_content() {
        use std::os::unix::fs::PermissionsExt;
        let root = duplicate_fixture("no-payload-reads");
        let mut entries = Vec::new();
        for (folder, name, bytes) in [
            ("A", "Game.chd", b"a".as_slice()),
            ("B", "Game.chd", b"different size".as_slice()),
            ("Japan", "Game (Japan).chd", b"variant".as_slice()),
        ] {
            std::fs::create_dir(root.path().join(folder)).unwrap();
            let path = root.path().join(folder).join(name);
            std::fs::write(&path, bytes).unwrap();
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o000)).unwrap();
            let mut row = entry("PSX", "Same title", None, "", "");
            row.row.kind = Kind::Play(Launch::File(path));
            entries.push(row);
        }
        assert_eq!(
            deduplicate(entries, &AtomicBool::new(false), &mut Vec::new(), &[])
                .unwrap()
                .unwrap()
                .len(),
            2
        );
    }

    #[test]
    fn arcade_copies_collapse_but_different_mra_launch_names_remain() {
        let root = duplicate_fixture("arcade-copies");
        let mut entries = Vec::new();
        for (folder, name) in [
            ("Original", "1941 (World).mra"),
            ("Organised", "1941 (World).mra"),
            ("Japan", "1941 (Japan).mra"),
        ] {
            std::fs::create_dir(root.path().join(folder)).unwrap();
            let path = root.path().join(folder).join(name);
            std::fs::write(&path, b"<misterromdescription/>").unwrap();
            let mut game = entry("Arcade", "1941", None, "", "");
            game.row.kind = Kind::Play(Launch::File(path));
            game.played = folder == "Organised";
            entries.push(game);
        }
        let rows = deduplicate(entries, &AtomicBool::new(false), &mut Vec::new(), &[])
            .unwrap()
            .unwrap();
        assert_eq!(
            rows.len(),
            2,
            "copies in organised directories are one game, different MRAs are variants"
        );
        let cat = Catalogue {
            entries: rows,
            ..Default::default()
        };
        assert_eq!(Query::default().matching(&cat).len(), 2);
        let query = Query {
            play_history: PlayHistory::Unplayed,
            ..Default::default()
        };
        let unplayed = query.matching(&cat);
        assert_eq!(unplayed.len(), 1);
        assert!(cat.entries[unplayed[0]].key().contains("1941 (Japan).mra"));
        let played_query = Query {
            play_history: PlayHistory::Played,
            ..Default::default()
        };
        let played = played_query.matching(&cat);
        assert_eq!(played.len(), 1);
        assert_ne!(played, unplayed);
        assert_eq!(
            toml::from_str::<Query>("unplayed = true")
                .unwrap()
                .play_history,
            PlayHistory::Unplayed
        );
        assert!(toml::from_str::<Query>("").unwrap().play_history.is_all());
        assert_eq!(
            toml::from_str::<Query>(&toml::to_string(&query).unwrap()).unwrap(),
            query
        );
    }

    #[test]
    fn zipped_copies_match_unpacked_launch_names_without_reading_roms() {
        let root = duplicate_fixture("zip-copies");
        let archive = root.path().join("Games.zip");
        std::fs::write(
            &archive,
            crate::zip::tests_archive(&["Copy/Game.nes", "Game (Japan).nes"], false),
        )
        .unwrap();
        let unpacked = root.path().join("Game.nes");
        std::fs::write(&unpacked, b"game").unwrap();
        let entries = [
            unpacked,
            archive.join("Copy/Game.nes"),
            archive.join("Game (Japan).nes"),
        ]
        .into_iter()
        .map(|path| {
            let mut game = entry("NES", "Game", None, "", "");
            game.row.kind = Kind::Play(Launch::File(path));
            game
        })
        .collect();
        assert_eq!(
            deduplicate(entries, &AtomicBool::new(false), &mut Vec::new(), &[])
                .unwrap()
                .unwrap()
                .len(),
            2
        );
    }

    #[test]
    fn missing_launch_descriptors_are_reported_without_discarding_healthy_entries() {
        let root = duplicate_fixture("missing");
        let healthy = root.path().join("Healthy.mgl");
        std::fs::write(&healthy, b"<mistergamedescription><rbf>NES</rbf><file path=\"Game.nes\"/></mistergamedescription>").unwrap();
        let mut entries = Vec::new();
        for path in [
            healthy.clone(),
            root.path().join("Deleted.mgl"),
            root.path().join("Deleted/Game.mgl"),
        ] {
            let mut game = entry("NES", "Game", None, "", "");
            game.row.kind = Kind::Play(Launch::File(path));
            entries.push(game);
        }
        let mut notices = Vec::new();
        let games = deduplicate(entries, &AtomicBool::new(false), &mut notices, &[])
            .unwrap()
            .unwrap();
        assert_eq!(games.len(), 1);
        assert_eq!(games[0].row.kind, Kind::Play(Launch::File(healthy)));
        assert_eq!(notices.len(), 2);
        assert!(notices
            .iter()
            .all(|notice| notice.contains("missing indexed game")));
        assert!(notices.iter().any(|notice| notice.contains("Deleted.mgl")));
        assert!(notices
            .iter()
            .any(|notice| notice.contains("Deleted/Game.mgl")));
    }

    #[test]
    fn cached_rom_references_need_no_live_file_or_directory_audit() {
        let root = duplicate_fixture("filename-case");
        let mut game = entry("NES", "Game", None, "", "");
        game.row.kind = Kind::Play(Launch::File(root.path().join("Missing/Game.nes")));
        let mut copy = game.clone();
        copy.row.kind = Kind::Play(Launch::File(root.path().join("Missing.zip/Copy/Game.nes")));
        let mut notices = Vec::new();
        let games = deduplicate(vec![game, copy], &AtomicBool::new(false), &mut notices, &[])
            .unwrap()
            .unwrap();
        assert_eq!(games.len(), 1, "the accepted library index supplies names and launch references, not a fresh filesystem audit");
        assert!(notices.is_empty());
    }

    #[test]
    fn malformed_launch_descriptors_are_not_reported_as_success() {
        let root = duplicate_fixture("malformed-descriptor");
        let path = root.path().join("Game.mgl");
        std::fs::write(&path, b"<mistergamedescription><rbf").unwrap();
        let mut game = entry("NES", "Game", None, "", "");
        game.row.kind = Kind::Play(Launch::File(path));
        assert!(deduplicate(vec![game], &AtomicBool::new(false), &mut Vec::new(), &[]).is_err());
    }

    #[cfg(unix)]
    #[test]
    fn organised_arcade_links_do_not_duplicate_the_original_mra() {
        let root = duplicate_fixture("symlinks");
        let game = root.path().join("1941 (World).mra");
        std::fs::write(&game, b"<misterromdescription/>").unwrap();
        std::fs::create_dir(root.path().join("Organised")).unwrap();
        let alias = root.path().join("Organised/1941 (World).mra");
        std::os::unix::fs::symlink(&game, &alias).unwrap();
        let mut original = entry("Arcade", "1941", None, "", "");
        original.row.kind = Kind::Play(Launch::File(game.clone()));
        let mut linked = original.clone();
        linked.row.kind = Kind::Play(Launch::File(alias));
        let rows = deduplicate(
            vec![linked, original],
            &AtomicBool::new(false),
            &mut Vec::new(),
            &[],
        )
        .unwrap()
        .unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(
            rows[0].row.kind,
            Kind::Play(Launch::File(game)),
            "the root entry wins over its organised alias"
        );
    }

    #[test]
    fn identical_mgl_copies_collapse_but_different_launch_targets_remain() {
        let root = duplicate_fixture("mgl");
        let mut rows = Vec::new();
        for folder in ["A", "B", "Japan"] {
            std::fs::create_dir(root.path().join(folder)).unwrap();
            let path = root.path().join(folder).join("Game.mgl");
            let game = if folder == "Japan" {
                "Japan.rom"
            } else {
                "Game.rom"
            };
            std::fs::write(&path, format!("<mistergamedescription><rbf>NES</rbf><setname same_dir=\"1\">NES</setname><file delay=\"1\" type=\"f\" index=\"0\" path=\"{game}\"/></mistergamedescription>"))
                .unwrap();
            let mut row = entry("NES", "Same title", None, "", "");
            row.row.kind = Kind::Play(Launch::File(path));
            rows.push(row);
        }
        assert_eq!(
            deduplicate(rows, &AtomicBool::new(false), &mut Vec::new(), &[])
                .unwrap()
                .unwrap()
                .len(),
            2,
            "Main resolves relative files against the core home, not the MGL's directory"
        );
    }

    #[test]
    fn dos_mgl_pack_literal_ampersands_do_not_abort_explore() {
        let root = duplicate_fixture("dos-mgl");
        let path = root.path().join("Command & Conquer Red Alert.mgl");
        std::fs::write(
            &path,
            "<mistergamedescription><rbf>_computer/ao486</rbf><file delay=\"0\" type=\"s\" index=\"2\" path=\"media/command & conquer red alert/command & conquer red alert.vhd\"/><reset delay=\"1\"/></mistergamedescription>",
        )
        .unwrap();
        let mut game = entry("ao486", "Command & Conquer Red Alert", None, "", "");
        game.row.kind = Kind::Play(Launch::File(path));
        let mut notices = Vec::new();
        let games = deduplicate(vec![game], &AtomicBool::new(false), &mut notices, &[])
            .unwrap()
            .unwrap();
        assert_eq!(
            games.len(),
            1,
            "Main accepts the existing pack's launch path"
        );
        assert!(notices.is_empty());
    }

    #[test]
    fn player_facet_totals_match_results_and_existing_collection_queries() {
        let mut catalogue = Catalogue::default();
        for (system, label) in [
            ("A", "1-4"),
            ("A", "2–4"),
            ("A", "1-3"),
            ("A", "5"),
            ("A", ""),
            ("B", "4+"),
        ] {
            let mut game = entry(system, label, None, "", "");
            game.row.details.players = label.to_string();
            catalogue.entries.push(game);
        }
        let facet = Facet::Metadata(Field::Players);
        let stored = r#"{"system":"A","fields":{"Players":{"Known":{"label":"4+","key":"4+"}}}}"#;
        let mut query: Query = serde_json::from_str(stored).unwrap();
        assert_eq!(
            query.matching(&catalogue),
            [0, 1, 3],
            "existing web and saved criteria use the installed ranges"
        );
        for (label, expected) in [
            ("4+", 3),
            ("4", 2),
            ("3", 3),
            ("1-4", 1),
            ("Unknown", 1),
            ("Any", 5),
        ] {
            let choices = query.choices(&catalogue, facet);
            let choice = choices.iter().find(|c| c.label() == label).unwrap();
            assert_eq!(choice.count, expected, "{label}");
            query.choose(facet, choice.criterion.clone());
            assert_eq!(query.matching(&catalogue).len(), expected, "{label}");
            let saved = toml::to_string(&query).unwrap();
            assert_eq!(toml::from_str::<Query>(&saved).unwrap(), query);
        }
        query = serde_json::from_str(stored).unwrap();
        query.title = "no match".into();
        assert_eq!(
            query
                .choices(&catalogue, facet)
                .iter()
                .find(|c| c.label() == "4+")
                .unwrap()
                .count,
            0
        );
    }

    #[test]
    fn filters_and_counts_use_other_constraints_and_preserve_zero_selection() {
        let catalogue = Catalogue {
            entries: vec![
                entry("a", "Alpha", Some("Action"), "Dev", "19910101"),
                entry("b", "Beta", Some("Puzzle"), "Dev", "1993"),
                entry("b", "Gamma", None, "", ""),
            ],
            ..Default::default()
        };
        let mut query = Query::default();
        query.choose(
            Facet::Metadata(Field::Developer),
            Some(Criterion::Known {
                label: "Dev".into(),
                key: "dev".into(),
            }),
        );
        query.choose(
            Facet::Metadata(Field::Genre),
            Some(Criterion::Known {
                label: "Missing".into(),
                key: "missing".into(),
            }),
        );
        assert!(query.matching(&catalogue).is_empty());
        let choices = query.choices(&catalogue, Facet::Metadata(Field::Genre));
        assert_eq!(choices[0].count, 2);
        assert!(choices
            .iter()
            .any(|choice| choice.label() == "Missing" && choice.count == 0));
        query.choose(Facet::Metadata(Field::Genre), None);
        query.choose(
            Facet::Decade,
            Some(Criterion::Known {
                label: "1990s".into(),
                key: "1990s".into(),
            }),
        );
        assert_eq!(query.matching(&catalogue), [0, 1]);
        query.fields = Default::default();
        query.decade = Some(Criterion::Unknown);
        assert_eq!(query.matching(&catalogue), [2]);
    }

    #[test]
    fn title_words_match_in_any_order_and_facet_counts_use_the_same_query() {
        let catalogue = Catalogue {
            entries: vec![
                entry("NES", "Super Mario Bros.", Some("Platform"), "", ""),
                entry("NES", "Mario Kart", Some("Racing"), "", ""),
            ],
            ..Default::default()
        };
        for title in [
            "super mario",
            "mario super",
            "SUPERMARIO",
            "  mario\t super  ",
        ] {
            let query = Query {
                title: title.into(),
                ..Default::default()
            };
            assert_eq!(
                query.matching(&catalogue),
                [0],
                "all requested words must match"
            );
            assert_eq!(query.choices(&catalogue, Facet::System)[0].count, 1);
        }
    }

    #[test]
    fn unchanged_worker_refresh_returns_the_same_projection_without_decoding_or_sorting() {
        let (_root, request) = fixture();
        let mut unchanged = Request {
            sources: request.sources.clone(),
            cache_dir: request.cache_dir.clone(),
            hidden: request.hidden.clone(),
            language: request.language.clone(),
            names: request.names,
            mra_filenames: request.mra_filenames,
            previous: None,
        };
        let cancel = AtomicBool::new(false);
        let catalogue = load(request, &cancel, |_| {}).unwrap().unwrap();
        assert!(!catalogue.signatures.is_empty());
        let pointer = catalogue.entries.as_ptr();
        unchanged.previous = Some(catalogue);
        let catalogue = load(unchanged, &cancel, |_| {
            panic!("unchanged owners need no traversal")
        })
        .unwrap()
        .unwrap();
        assert_eq!(catalogue.entries.as_ptr(), pointer);
    }

    #[test]
    fn a_name_setting_changed_outside_explore_reprojects_the_reused_catalogue_only() {
        let (_root, request) = fixture();
        let mut changed = Request {
            sources: request.sources.clone(),
            cache_dir: request.cache_dir.clone(),
            hidden: request.hidden.clone(),
            language: request.language.clone(),
            names: crate::name_display::GameNameDisplay::RemoveParentheses,
            mra_filenames: false,
            previous: None,
        };
        let cancel = AtomicBool::new(false);
        let mut catalogue = load(request, &cancel, |_| {}).unwrap().unwrap();
        catalogue.entries[0].original_name = "Canonical (USA)".into();
        catalogue.present_names(crate::name_display::GameNameDisplay::Full, false);
        let query = Query {
            title: "USA".into(),
            ..Default::default()
        };
        assert_eq!(query.matching(&catalogue).len(), 1);
        changed.previous = Some(catalogue);
        let catalogue = load(changed, &cancel, |_| {
            panic!("a display change must not reread owners")
        })
        .unwrap()
        .unwrap();
        assert!(query.matching(&catalogue).is_empty());
        assert!(catalogue
            .entries
            .iter()
            .any(|entry| entry.original_name == "Canonical (USA)"));
    }

    #[test]
    fn identical_titles_and_paths_do_not_merge_different_owners() {
        let a = entry("a", "Same", None, "", "");
        let mut b = a.clone();
        b.system = "b".into();
        assert_ne!(a.key(), b.key());
        assert_eq!(a.key(), a.clone().key());
    }

    #[test]
    fn cancelling_a_ready_but_unconsumed_result_returns_to_the_origin() {
        let (sender, receiver) = mpsc::channel();
        let job = Job {
            receiver,
            cancelled: Arc::new(AtomicBool::new(false)),
        };
        sender
            .send(Event::Ready(Snapshot {
                data: Arc::new(Catalogue::default()),
                rebuilt: true,
            }))
            .unwrap();
        job.cancel();
        assert!(matches!(job.try_recv(), Some(Event::Cancelled)));
    }

    #[test]
    fn saved_criteria_roundtrip_and_names_are_unique_without_renaming_ids() {
        let mut collections = BTreeMap::new();
        let (id, next) = next_collection_id(&collections, 1);
        let collection = Collection {
            name: "Action games".into(),
            query: Query {
                title: "alpha".into(),
                ..Default::default()
            },
        };
        collections.insert(id.clone(), collection.clone());
        assert!(collection_name(" ACTION GAMES ", &collections, None).is_err());
        assert!(collection_name("Action games", &collections, Some(&id)).is_ok());
        assert_ne!(id, next_collection_id(&collections, next).0);
        collections.remove(&id);
        assert_ne!(
            id,
            next_collection_id(&collections, next).0,
            "removed IDs must never retarget Home shortcuts"
        );
        let text = toml::to_string(&collection).unwrap();
        assert_eq!(toml::from_str::<Collection>(&text).unwrap(), collection);
        let mut query = collection.query;
        query.fields[Field::Year.index()] = Some(Criterion::Unknown);
        query.choose(
            Facet::Metadata(Field::Genre),
            Some(Criterion::Known {
                label: "Action".into(),
                key: "action".into(),
            }),
        );
        let resume = Resume {
            query: query.clone(),
            origin: None,
            pivots: vec![(query.clone(), 17)],
            collection_edits: Vec::new(),
        };
        let text = toml::to_string(&resume).unwrap();
        let saved: Resume = toml::from_str(&text).unwrap();
        assert_eq!(saved.query, query);
        assert_eq!(saved.pivots, resume.pivots);
    }

    struct Fixture(PathBuf);
    fn duplicate_fixture(name: &str) -> Fixture {
        let root = std::env::temp_dir().join(format!(
            "degauss-explore-dedup-{name}-{}",
            std::process::id()
        ));
        std::fs::create_dir_all(&root).unwrap();
        Fixture(root)
    }
    impl Fixture {
        fn path(&self) -> &std::path::Path {
            &self.0
        }
    }
    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
    fn fixture() -> (Fixture, Request) {
        let root = (0..)
            .find_map(|index| {
                let path = std::env::temp_dir()
                    .join(format!("degauss-explore-{}-{index}", std::process::id()));
                match std::fs::create_dir(&path) {
                    Ok(()) => Some(Fixture(path)),
                    Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => None,
                    Err(error) => panic!("Explore fixture: {error}"),
                }
            })
            .unwrap();
        let table = crate::systems::parse_table(
            include_str!("../assets/systems.toml"),
            std::path::Path::new("systems.toml"),
        )
        .unwrap();
        let mut sources = Vec::new();
        for id in ["NES", "SNES"] {
            let path = root.path().join(id);
            std::fs::create_dir_all(path.join("Hidden")).unwrap();
            let extension = if id == "NES" { "nes" } else { "sfc" };
            std::fs::write(path.join(format!("Alpha.{extension}")), b"fixture").unwrap();
            std::fs::write(path.join(format!("Hidden/Secret.{extension}")), b"fixture").unwrap();
            std::fs::write(path.join("gamelist.xml"), format!("<gameList><game><path>Alpha.{extension}</path><name>Gamelist title</name><genre>Action</genre><desc>On demand only</desc></game></gameList>")).unwrap();
            let found = crate::systems::FoundSystem {
                def: table.iter().find(|system| system.id == id).unwrap().clone(),
                paths: vec![path],
                logo_dir: None,
                menu_folder: None,
            };
            let config = found.to_config();
            let library = crate::browse::Library::open(&config).unwrap();
            crate::cache::save_system(
                &root.path().join("cache"),
                id,
                &crate::cache::build_system(&library),
            )
            .unwrap();
            sources.push(Source {
                id: id.into(),
                name: id.into(),
                category: "Consoles".into(),
                config,
                pack: None,
                error: None,
                revision: 0,
            });
        }
        let request = Request {
            cache_dir: root.path().join("cache"),
            sources,
            hidden: HashSet::new(),
            language: None,
            names: Default::default(),
            mra_filenames: false,
            previous: None,
        };
        (root, request)
    }

    #[test]
    fn available_duplicate_root_supplies_the_launch_without_losing_play_marks_or_reopening_zips() {
        let (root, mut initial) = fixture();
        initial.sources.truncate(1);
        let cache_dir = initial.cache_dir.clone();
        let src = &mut initial.sources[0];
        let primary = PathBuf::from(&src.config.path);
        let other = root.path().join("extra").join("NES");
        std::fs::create_dir_all(&other).unwrap();
        for p in [&primary, &other] {
            std::fs::write(p.join("Orbit.nes"), b"media").unwrap();
        }
        src.config
            .extra_paths
            .push(other.to_string_lossy().into_owned());
        let archive = other.join("Games.zip");
        std::fs::write(
            &archive,
            crate::zip::tests_archive(&["Inside.nes", "Sibling.nes"], false),
        )
        .unwrap();
        let config = src.config.clone();
        let rebuild = || {
            let library = crate::browse::Library::open(&config).unwrap();
            crate::cache::save_system(&cache_dir, "NES", &crate::cache::build_system(&library))
                .unwrap();
        };
        rebuild();
        crate::history::Played::record(
            &cache_dir.with_file_name("last-played.toml"),
            &crate::history::Entry {
                system: "NES".into(),
                name: "Orbit".into(),
                launch: Launch::File(primary.join("Orbit.nes")),
            },
        )
        .unwrap();
        let request = || Request {
            sources: initial.sources.clone(),
            cache_dir: cache_dir.clone(),
            hidden: HashSet::new(),
            language: None,
            names: Default::default(),
            mra_filenames: false,
            previous: None,
        };
        let shared = SharedCatalogue::default();
        let stop = AtomicBool::new(false);
        let expect = |snapshot: &Catalogue, path: &std::path::Path| {
            let rows:Vec<_>=snapshot.entries.iter().filter(|e|matches!(&e.row.kind,Kind::Play(Launch::File(p)) if p.ends_with("Orbit.nes"))).collect();
            assert_eq!(rows.len(), 1);
            assert!(rows[0].played);
            assert_eq!(
                rows[0].row.kind,
                Kind::Play(Launch::File(path.join("Orbit.nes")))
            );
        };
        let first = shared.read(request(), &stop, |_| {}).unwrap().unwrap();
        expect(&first, &primary);
        let offline = primary.with_extension("disconnected");
        std::fs::rename(&primary, &offline).unwrap();
        let next = shared.read(request(), &stop, |_| {}).unwrap().unwrap();
        expect(&next, &other);
        std::fs::rename(&offline, &primary).unwrap();
        let restored = shared.read(request(), &stop, |_| {}).unwrap().unwrap();
        expect(&restored, &primary);
        std::fs::write(
            &archive,
            crate::zip::tests_archive(&["Replacement.nes", "Sibling.nes"], false),
        )
        .unwrap();
        let warm = shared
            .read(request(), &stop, |_| {
                panic!("a prompt must not rescan the archive")
            })
            .unwrap()
            .unwrap();
        assert!(Arc::ptr_eq(&warm.data, &restored.data));
        assert!(crate::zip::validate_member_for_launch(&archive.join("Inside.nes")).is_err());
        rebuild();
        let rebuilt = shared.read(request(), &stop, |_| {}).unwrap().unwrap();
        for (member, expected) in [
            ("Inside.nes", false),
            ("Replacement.nes", true),
            ("Sibling.nes", true),
        ] {
            assert_eq!(rebuilt.entries.iter().any(|e| matches!(&e.row.kind,Kind::Play(Launch::File(p)) if p==&archive.join(member))),expected);
        }
    }

    #[test]
    fn repaired_play_ledger_refreshes_marks_even_if_only_another_system_was_rebuilt() {
        for other_changed in [false, true] {
            let (root, initial) = fixture();
            let recent = initial.cache_dir.with_file_name("last-played.toml");
            let ledger = recent.with_file_name("played-games.toml");
            std::fs::write(&ledger, "[broken").unwrap();
            let request = |change: bool| {
                let mut sources = initial.sources.clone();
                if change {
                    sources[1].revision += 1;
                }
                Request {
                    sources,
                    cache_dir: initial.cache_dir.clone(),
                    hidden: HashSet::new(),
                    language: None,
                    names: Default::default(),
                    mra_filenames: false,
                    previous: None,
                }
            };
            let shared = SharedCatalogue::default();
            let stop = AtomicBool::new(false);
            assert!(shared
                .read(request(false), &stop, |_| {})
                .unwrap()
                .unwrap()
                .played_error
                .is_some());
            std::fs::rename(&ledger, ledger.with_extension("bad")).unwrap();
            let launch = Launch::File(root.path().join("NES/Alpha.nes"));
            crate::history::Played::record(
                &recent,
                &crate::history::Entry {
                    system: "NES".into(),
                    name: "Alpha".into(),
                    launch: launch.clone(),
                },
            )
            .unwrap();
            let repaired = shared
                .read(request(other_changed), &stop, |_| {})
                .unwrap()
                .unwrap();
            assert!(repaired.played_error.is_none());
            assert!(repaired
                .entries
                .iter()
                .any(|e| e.played && e.row.kind == Kind::Play(launch.clone())));
            let warm = shared
                .read(request(other_changed), &stop, |_| {
                    panic!("repaired history must be reusable")
                })
                .unwrap()
                .unwrap();
            assert!(Arc::ptr_eq(&warm.data, &repaired.data));
        }
    }

    #[test]
    fn shared_explorer_reuses_the_same_rows_without_rereading_indexes_and_updates_only_changed_sources(
    ) {
        let (_root, initial) = fixture();
        let cancel = AtomicBool::new(false);
        let request = || Request {
            sources: initial.sources.clone(),
            cache_dir: initial.cache_dir.clone(),
            hidden: initial.hidden.clone(),
            language: initial.language.clone(),
            names: initial.names,
            mra_filenames: initial.mra_filenames,
            previous: None,
        };
        let shared = SharedCatalogue::default();
        let first = shared.read(request(), &cancel, |_| {}).unwrap().unwrap();
        assert!(first.rebuilt);
        let entry = first.entries.iter().find(|e| e.system == "NES").unwrap();
        let Kind::Play(launch) = &entry.row.kind else {
            panic!("expected an indexed game")
        };
        let owner = initial.sources.iter().find(|s| s.id == "NES").unwrap();
        let (row, provider) = shared
            .cached_game(&initial, owner, launch)
            .expect("a displayed game must not need a second copy of its whole system index");
        assert_eq!(row.name, entry.original_name);
        assert!(provider.is_none());
        let mut newer = owner.clone();
        newer.revision += 1;
        assert!(
            shared.cached_game(&initial, &newer, launch).is_none(),
            "a changed index must read the authoritative game data"
        );
        for _ in 0..3 {
            let next = shared
                .clone()
                .read(request(), &cancel, |_| {
                    panic!("a warm reader must not visit any indexes")
                })
                .unwrap()
                .unwrap();
            assert!(!next.rebuilt && Arc::ptr_eq(&first.data, &next.data));
        }
        let mut changed = request();
        let source = &mut changed.sources[0];
        let changed_name = source.name.clone();
        source.revision += 1;
        let mut rebuilt = vec![];
        let interrupted = || {
            let mut req = request();
            req.sources[0].revision += 1;
            req
        };
        assert!(shared
            .read(interrupted(), &cancel, |_| cancel
                .store(true, Ordering::Relaxed))
            .unwrap()
            .is_none());
        cancel.store(false, Ordering::Relaxed);
        assert!(Arc::ptr_eq(
            &first.data,
            &shared
                .read(request(), &cancel, |_| panic!(
                    "cancel discarded the previous catalogue"
                ))
                .unwrap()
                .unwrap()
                .data
        ));
        assert!(
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| shared.read(
                interrupted(),
                &cancel,
                |_| panic!("failed worker")
            )))
            .is_err()
        );
        assert!(Arc::ptr_eq(
            &first.data,
            &shared
                .read(request(), &cancel, |_| panic!(
                    "worker failure discarded the previous catalogue"
                ))
                .unwrap()
                .unwrap()
                .data
        ));
        let refreshed = shared
            .read(changed, &cancel, |s| {
                if let Some(id) = s.strip_suffix(": checking duplicate references") {
                    rebuilt.push(id.to_owned())
                }
            })
            .unwrap()
            .unwrap();
        assert_eq!(rebuilt, [changed_name]);
        assert!(refreshed.rebuilt && !Arc::ptr_eq(&refreshed.data, &first.data));
        assert_eq!(
            first.entries.len(),
            refreshed.entries.len(),
            "an open reader retains its stable selection"
        );

        // The index can be temporarily unreadable after stat. Restoring the
        // exact same file need not change its length, timestamps or revision.
        // Exercise a read of the authoritative source, not a saved search hit.
        std::fs::remove_file(initial.cache_dir.join("explore-catalogue.bin")).unwrap();
        let shared = SharedCatalogue::default();
        let source = &initial.sources[0];
        let index = crate::cache::system_path(&initial.cache_dir, &source.id);
        let saved = index.with_extension("unreadable-index-test");
        let partial = shared
            .read(request(), &cancel, |s| {
                if s == source.name {
                    std::fs::rename(&index, &saved).unwrap();
                    std::fs::create_dir(&index).unwrap();
                }
            })
            .unwrap()
            .unwrap();
        assert!(!partial.omitted.is_empty());
        assert!(!partial
            .entries
            .iter()
            .any(|entry| entry.system == source.id));
        std::fs::remove_dir(&index).unwrap();
        std::fs::rename(&saved, &index).unwrap();
        let mut reread = vec![];
        let recovered = shared
            .read(request(), &cancel, |s| {
                if let Some(name) = s.strip_suffix(": checking duplicate references") {
                    reread.push(name.to_owned());
                }
            })
            .unwrap()
            .unwrap();
        assert_eq!(reread.as_slice(), std::slice::from_ref(&source.name));
        assert!(recovered.omitted.is_empty());
        assert_eq!(recovered.entries.len(), first.entries.len());
        assert!(Arc::ptr_eq(
            &recovered.data,
            &shared
                .read(request(), &cancel, |_| panic!(
                    "healthy indexes were read again"
                ))
                .unwrap()
                .unwrap()
                .data
        ));
        // This case specifically disconnects the drive during the source read.
        std::fs::remove_file(initial.cache_dir.join("explore-catalogue.bin")).unwrap();
        let unplugged = SharedCatalogue::default();
        let mount = std::path::Path::new(&source.config.path);
        let disconnected = mount.with_extension("disconnected");
        let offline = unplugged
            .read(request(), &cancel, |s| {
                if s == source.name {
                    std::fs::rename(mount, &disconnected).unwrap();
                }
            })
            .unwrap()
            .unwrap();
        assert!(!offline.omitted.is_empty());
        let again = unplugged
            .read(request(), &cancel, |_| {
                panic!("stable offline storage rescanned")
            })
            .unwrap()
            .unwrap();
        assert!(Arc::ptr_eq(&again.data, &offline.data));
        std::fs::rename(&disconnected, mount).unwrap();
        let mut read = Vec::new();
        let online = unplugged
            .read(request(), &cancel, |s| {
                if let Some(name) = s.strip_suffix(": checking duplicate references") {
                    read.push(name.to_owned());
                }
            })
            .unwrap()
            .unwrap();
        assert_eq!(read.as_slice(), std::slice::from_ref(&source.name));
        assert!(online.omitted.is_empty() && online.entries.len() == first.entries.len());
        let attached_during_read = SharedCatalogue::default();
        std::fs::rename(mount, &disconnected).unwrap();
        let recovered = attached_during_read
            .read(request(), &cancel, |s| {
                if s == source.name {
                    std::fs::rename(&disconnected, mount).unwrap();
                }
            })
            .unwrap()
            .unwrap();
        assert!(recovered.omitted.is_empty());
        let already_online = attached_during_read
            .read(request(), &cancel, |_| {
                panic!("successful read must carry its online stamp")
            })
            .unwrap()
            .unwrap();
        assert!(Arc::ptr_eq(&recovered.data, &already_online.data));
    }

    #[test]
    fn indexed_traversal_respects_hidden_subtrees_reuses_unchanged_owners_and_cancels() {
        let (root, mut request) = fixture();
        let mut changed = Request {
            sources: request.sources.clone(),
            cache_dir: request.cache_dir.clone(),
            hidden: HashSet::new(),
            language: None,
            names: Default::default(),
            mra_filenames: false,
            previous: None,
        };
        request
            .hidden
            .insert(format!("d:{}/Hidden", request.sources[0].config.path));
        let cancel = AtomicBool::new(false);
        let catalogue = load(request, &cancel, |_| {}).unwrap().unwrap();
        assert_eq!(catalogue.entries.len(), 3);
        assert!(catalogue
            .entries
            .iter()
            .all(|entry| entry.row.details.desc.is_empty()));
        let pointer = catalogue
            .entries
            .iter()
            .find(|entry| entry.system == "NES")
            .unwrap()
            .row
            .name
            .as_ptr();
        changed
            .hidden
            .insert(format!("d:{}/Hidden", changed.sources[0].config.path));
        changed
            .hidden
            .insert(format!("d:{}/Hidden", changed.sources[1].config.path));
        changed.previous = Some(catalogue);
        let catalogue = load(changed, &cancel, |_| {}).unwrap().unwrap();
        assert_eq!(catalogue.entries.len(), 2);
        assert_eq!(
            catalogue
                .entries
                .iter()
                .find(|entry| entry.system == "NES")
                .unwrap()
                .row
                .name
                .as_ptr(),
            pointer,
            "unchanged system rows must move, not be decoded or cloned again"
        );
        drop(root);
        let (_root, request) = fixture();
        cancel.store(true, Ordering::Relaxed);
        assert!(load(request, &cancel, |_| {}).unwrap().is_none());
    }

    #[test]
    fn selected_pack_uses_prepared_metadata_and_never_falls_back_to_gamelist() {
        let (root, mut request) = fixture();
        let healthy = request.sources[1].clone();
        request.sources.truncate(1);
        let pack = root.path().join("docs");
        std::fs::create_dir_all(&pack).unwrap();
        request.sources[0].pack = Some(pack.clone());
        let cancel = AtomicBool::new(false);
        let missing = load(request, &cancel, |_| {}).unwrap().unwrap();
        assert!(missing.entries.is_empty());
        assert_eq!(missing.omitted.len(), 1);
        assert!(missing.omitted[0].contains("not prepared"));
        let (_unused, mut request) = fixture();
        request.cache_dir = root.path().join("cache");
        request.sources.truncate(1);
        request.sources.push(healthy);
        request.sources[0].config.path = root.path().join("NES").to_string_lossy().into_owned();
        request.sources[0].pack = Some(pack.clone());
        let library = crate::browse::Library::open_source_neutral(
            &request.sources[0].config,
            Default::default(),
        )
        .unwrap();
        let cache = crate::cache::build_system(&library);
        let launch = cache
            .folders
            .values()
            .flat_map(|folder| &folder.rows)
            .find_map(|row| match &row.kind {
                Kind::Play(launch @ Launch::File(path)) if path.ends_with("Alpha.nes") => {
                    Some(launch.clone())
                }
                _ => None,
            })
            .unwrap();
        crate::cache::install_transactional(
            &request.cache_dir,
            crate::cache::CacheKind::ArtworkPack,
            &[crate::cache::StagedSystemCache {
                id: "NES".into(),
                cache,
                fingerprints: Default::default(),
                fingerprints_complete: true,
            }],
        )
        .unwrap();
        let prepared = std::collections::HashMap::from([(
            launch,
            crate::artwork_pack::PackPresentation {
                name: Some("Pack title".into()),
                genre: Some("Puzzle".into()),
                ..Default::default()
            },
        )]);
        crate::cache::save_pack_state(
            &request.cache_dir,
            "NES",
            &crate::cache::PackSourceState {
                accepted: Some(crate::cache::AcceptedSource {
                    picture_type: crate::artwork_pack::PictureType::BoxArt,
                    docs_root: pack.to_string_lossy().into_owned(),
                    language: None,
                    signature: None,
                    cache_marker: 0,
                    health: crate::artwork_pack::ProviderHealth::Ready,
                    diagnostics: vec![],
                    skipped_entries: 0,
                }),
                declined: None,
            },
            &prepared,
        )
        .unwrap();
        let search = disk_cases::request(&request);
        let catalogue = load(request, &cancel, |_| {}).unwrap().unwrap();
        assert!(catalogue.omitted.is_empty());
        assert!(catalogue
            .entries
            .iter()
            .any(|entry| entry.row.name == "Pack title"
                && entry.row.genre.as_deref() == Some("Puzzle")));
        assert!(!catalogue
            .entries
            .iter()
            .any(|entry| entry.system == "NES" && entry.row.name == "Gamelist title"));
        for first in [true, false] {
            let saved = SharedCatalogue::default()
                .read(disk_cases::request(&search), &cancel, |_| {})
                .unwrap()
                .unwrap();
            assert_eq!(saved.rebuilt, first);
            assert!(
                saved.providers.contains_key("NES"),
                "reopening must reattach the selected artwork provider"
            );
            assert!(saved
                .entries
                .iter()
                .any(|e| e.row.name == "Pack title" && e.row.genre.as_deref() == Some("Puzzle")));
        }
        let observed = search.observations(&cancel);
        let prepared = crate::cache::artwork_pack_prepared_path(&search.cache_dir, "NES");
        let backup = prepared.with_extension("bak");
        std::fs::rename(&prepared, &backup).unwrap();
        let src = &search.sources[0];
        let missing = prepared_provider(&search, src, src.pack.as_deref().unwrap(), |_| ())
            .err()
            .unwrap();
        assert!(missing.to_string().contains("prepared metadata is missing"));
        assert!(
            matches!(disk::open(&search, &observed, &cancel), Ok(None)),
            "the source stamp changed after the initial observation"
        );
        // A concurrent Pack transaction can move the prepared file before
        // the lookup and invalidate this reader before it accepts the result.
        let superseded = disk::open_before_acceptance(&search, &observed, &cancel, || {
            let _guard = disk::before_source_write(&search.cache_dir).unwrap();
            std::fs::rename(&backup, &prepared).unwrap();
        })
        .unwrap();
        assert!(superseded.is_none());
        assert!(SharedCatalogue::default()
            .read(disk_cases::request(&search), &cancel, |_| {})
            .unwrap()
            .unwrap()
            .providers
            .contains_key("NES"));
        let observed = search.observations(&cancel);
        let meta = prepared.metadata().unwrap();
        let valid_state = crate::cache::load_pack_source_state(&search.cache_dir, "NES")
            .unwrap()
            .unwrap();
        let valid_map = crate::cache::load_pack_prepared_map(&search.cache_dir, "NES")
            .unwrap()
            .unwrap();
        std::fs::write(&prepared, vec![0xff; meta.len() as usize]).unwrap();
        std::fs::File::options()
            .write(true)
            .open(&prepared)
            .unwrap()
            .set_modified(meta.modified().unwrap())
            .unwrap();
        assert_eq!(search.observations(&cancel).durable, observed.durable);
        let actual = prepared_provider(&search, src, src.pack.as_deref().unwrap(), |_| ())
            .err()
            .unwrap();
        let result = SharedCatalogue::default().read(disk_cases::request(&search), &cancel, |_| {});
        let rows = result
            .expect("a failing saved Pack must not discard healthy systems")
            .unwrap();
        assert!(rows.entries.iter().any(|e| e.system == "SNES"));
        assert!(!rows.entries.iter().any(|e| e.system == "NES"));
        assert!(
            rows.omitted
                .iter()
                .any(|notice| notice.contains(&actual.to_string())),
            "the failing system retains its real Pack error"
        );
        crate::cache::save_pack_state(&search.cache_dir, "NES", &valid_state, &valid_map).unwrap();
        let restored = SharedCatalogue::default()
            .read(disk_cases::request(&search), &cancel, |_| {})
            .unwrap()
            .unwrap();
        assert!(restored.omitted.is_empty() && restored.providers.contains_key("NES"));
        assert!(restored.entries.iter().any(|e| e.system == "SNES"));
        let meta = prepared.metadata().unwrap();
        let mut replacement = valid_map.clone();
        replacement.values_mut().next().unwrap().name = Some("Next title".into());
        let bytes = crate::cache::encode_pack_prepared(&replacement).unwrap();
        assert_eq!(bytes.len() as u64, meta.len());
        std::fs::write(&prepared, bytes).unwrap();
        std::fs::File::options()
            .write(true)
            .open(&prepared)
            .unwrap()
            .set_modified(meta.modified().unwrap())
            .unwrap();
        let current = SharedCatalogue::default()
            .read(disk_cases::request(&search), &cancel, |_| {})
            .unwrap()
            .unwrap();
        assert!(
            current
                .entries
                .iter()
                .any(|e| e.system == "NES" && e.original_name == "Next title"),
            "a valid replacement Pack must not be paired with rows from the old preparation"
        );
        assert!(current.entries.iter().any(|e| e.system == "SNES"));
    }
}
