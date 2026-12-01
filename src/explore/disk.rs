//! The optional, on-demand copy of the shared search catalogue. The ordinary
//! per-system indexes remain authoritative. Neither Home nor the index walker
//! needs to open the saved games.
use super::*;
use ring::rand::{SecureRandom, SystemRandom};
use std::borrow::Cow;
use std::fs::File;
use std::io::{self, BufWriter, Read, Write};
use std::path::Path;

const FILE: &str = "explore-catalogue.bin";
const PART: &str = "explore-catalogue.part";
const GENERATION: &str = "explore-catalogue.generation";
const WRITER: &str = "explore-catalogue.lock";
const MAGIC: &[u8; 4] = b"DGEC";
const FORMAT: u8 = 2;
pub(crate) type Ticket = [u8; 16];
pub(super) type Descriptors = BTreeMap<PathBuf, Option<[u8; 32]>>;

fn ioerr(path: &Path, e: io::Error) -> DegaussError {
    DegaussError::io("shared games cache", path, e)
}

pub(super) fn is_coordination_error(dir: &Path, error: &DegaussError) -> bool {
    match error {
        DegaussError::Io {
            what: "shared games cache",
            path,
            ..
        }
        | DegaussError::Malformed {
            what: "shared games cache",
            path,
            ..
        } => path == dir || path == &dir.join(GENERATION),
        _ => false,
    }
}

fn locked(dir: &Path) -> Result<File> {
    let f = File::open(dir).map_err(|e| ioerr(dir, e))?;
    f.lock().map_err(|e| ioerr(dir, e))?;
    Ok(f)
}

#[cfg(test)]
std::thread_local! {
    pub(super) static LOCK_CONTENDED: std::cell::Cell<Option<std::sync::mpsc::Sender<PathBuf>>> = const { std::cell::Cell::new(None) };
    pub(super) static CHECKED_SHORTCUTS: std::cell::Cell<Option<Box<dyn FnOnce()>>> = const { std::cell::Cell::new(None) };
    pub(super) static PRESENTED_NAMES: std::cell::Cell<Option<Box<dyn FnOnce()>>> = const { std::cell::Cell::new(None) };
    pub(super) static PREPARED_GAME: std::cell::Cell<Option<Box<dyn FnOnce()>>> = const { std::cell::Cell::new(None) };
}

fn search_lock(file: &File, path: &Path, stop: &AtomicBool) -> Result<bool> {
    while !stop.load(Ordering::Relaxed) {
        match file.try_lock() {
            Ok(()) => return Ok(true),
            Err(std::fs::TryLockError::WouldBlock) => {
                #[cfg(test)]
                if let Some(observer) = LOCK_CONTENDED.take() {
                    observer
                        .send(path.to_path_buf())
                        .expect("lock test receiver");
                }
                std::thread::sleep(std::time::Duration::from_millis(40));
            }
            Err(std::fs::TryLockError::Error(e)) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(std::fs::TryLockError::Error(e)) => return Err(ioerr(path, e)),
        }
    }
    Ok(false)
}

fn search_directory(dir: &Path, stop: &AtomicBool) -> Result<Option<File>> {
    let file = File::open(dir).map_err(|e| ioerr(dir, e))?;
    Ok(search_lock(&file, dir, stop)?.then_some(file))
}

fn remove_if_present(p: &Path) -> Result<bool> {
    match std::fs::remove_file(p) {
        Ok(()) => Ok(true),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(ioerr(p, e)),
    }
}

/// Keep the guard through source publication/rollback. An interrupted writer
/// cannot leave the former search current; a concurrent builder loses its
/// publication ticket rather than installing rows from before this change.
pub(crate) fn before_source_write(dir: &Path) -> Result<File> {
    std::fs::create_dir_all(dir).map_err(|e| ioerr(dir, e))?;
    let guard = locked(dir)?;
    let generation = dir.join(GENERATION);
    match std::fs::symlink_metadata(&generation) {
        Ok(m) if m.file_type().is_file() && m.len() == 16 => {
            // Invalidate the directory entry, not the contents of a potentially
            // read-only file. Search writers coordinate on a separate stable lock.
            remove_if_present(&generation)?;
            guard.sync_all().map_err(|e| ioerr(dir, e))?;
        }
        Ok(_) => {} // Anything except a regular, complete marker is already invalid.
        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
        Err(e) => return Err(ioerr(&generation, e)),
    }
    // Space recovery only. The durable invalidation above, not removal of an
    // optional file, determines whether any earlier rows may be reused.
    if let Err(e) = remove_if_present(&dir.join(FILE)) {
        crate::note(&format!("search cache cleanup: {e}"));
    }
    Ok(guard)
}

#[derive(Serialize, Deserialize)]
struct DiskData<'a> {
    // The in-process revision counts start over on restart. Keep their original
    // export key for the already published Discover mapping, but validate disk
    // reuse against persistent inputs and rebind to the current reader's counts.
    sources: Cow<'a, BTreeMap<String, String>>,
    export_sources: Cow<'a, BTreeMap<String, String>>,
    entries: Cow<'a, [Entry]>,
    notices: Cow<'a, BTreeMap<String, Vec<String>>>,
    providers: BTreeMap<String, [u8; 32]>,
    descriptors: Cow<'a, BTreeMap<String, Descriptors>>,
    names: crate::name_display::GameNameDisplay,
    mra_filenames: bool,
}

pub(super) fn content_id(bytes: &[u8]) -> [u8; 32] {
    use sha2::{Digest, Sha256};
    Sha256::digest(bytes).into()
}

pub(super) fn descriptor(path: &Path) -> Result<(String, [u8; 32])> {
    let text = crate::favorites::read_mgl_text(path, "Explore MGL")?;
    let signature = content_id(text.as_bytes());
    Ok((text, signature))
}

pub(super) fn descriptors_match(list: &Descriptors, stop: &AtomicBool) -> Result<bool> {
    for (path, expected) in list {
        if stop.load(Ordering::Relaxed) {
            return Ok(false);
        }
        let actual = match descriptor(path) {
            Ok((_, hash)) => Some(hash),
            Err(DegaussError::Io { source, .. }) if source.kind() == io::ErrorKind::NotFound => {
                None
            }
            Err(error) => return Err(error),
        };
        if actual != *expected {
            return Ok(false);
        }
    }
    #[cfg(test)]
    if let Some(observe) = CHECKED_SHORTCUTS.take() {
        observe();
    }
    Ok(true)
}

fn open_optional(p: &Path) -> Result<Option<File>> {
    let mut options = File::options();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(libc::O_NONBLOCK | libc::O_NOFOLLOW);
    }
    match options.open(p) {
        Ok(f) if f.metadata().map_err(|e| ioerr(p, e))?.is_file() => Ok(Some(f)),
        Ok(_) => Err(DegaussError::malformed(
            "shared games cache",
            p,
            "not a regular file",
        )),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(ioerr(p, e)),
    }
}

// Never removed by an index commit. Writers from different source generations
// therefore still exclude one another while they use the same staging path.
fn writer_lock_file(dir: &Path) -> Result<File> {
    let path = dir.join(WRITER);
    if let Some(file) = open_optional(&path)? {
        return Ok(file);
    }
    match File::create_new(&path) {
        Ok(file) => Ok(file),
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
            open_optional(&path)?.ok_or_else(|| ioerr(&path, io::ErrorKind::NotFound.into()))
        }
        Err(e) => Err(ioerr(&path, e)),
    }
}

fn generation(dir: &Path) -> Result<Option<Ticket>> {
    let path = dir.join(GENERATION);
    match std::fs::symlink_metadata(&path) {
        Ok(m) if m.is_file() && m.len() == 16 => {}
        Ok(_) => return Ok(None),
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(ioerr(&path, e)),
    }
    let Some(mut f) = open_optional(&path)? else {
        return Ok(None);
    };
    let mut id = [0; 16];
    match f.read_exact(&mut id) {
        Ok(()) => Ok(Some(id)),
        Err(e) if e.kind() == io::ErrorKind::UnexpectedEof => Ok(None),
        Err(e) => Err(ioerr(&path, e)),
    }
}

pub(super) fn current(dir: &Path, ticket: &Ticket) -> Result<bool> {
    Ok(generation(dir)?.as_ref() == Some(ticket))
}

/// A browser worker can retain a system index without ever opening Explore.
/// Reserve only the publication marker, never the combined search data.
pub(crate) fn system_read_ticket(
    dir: &Path,
    index: &Path,
    stop: &AtomicBool,
) -> Result<Option<Ticket>> {
    if let Some(ticket) = generation(dir)? {
        return Ok(Some(ticket));
    }
    if !index.is_file() {
        return Ok(None);
    }
    Ok(Pending::begin(dir, stop)?.map(|pending| pending.ticket))
}

pub(super) struct Pending {
    dir: PathBuf,
    pub(super) ticket: Ticket,
}
impl Pending {
    pub(super) fn begin(dir: &Path, stop: &AtomicBool) -> Result<Option<Self>> {
        let Some(guard) = search_directory(dir, stop)? else {
            return Ok(None);
        };
        let ticket = if let Some(ticket) = generation(dir)? {
            ticket
        } else {
            let p = dir.join(GENERATION);
            match std::fs::symlink_metadata(&p) {
                Ok(m) if m.is_file() => {
                    remove_if_present(&p)?;
                }
                Ok(_) => {
                    return Err(DegaussError::malformed(
                        "shared games cache",
                        &p,
                        "the generation marker is not a regular file",
                    ))
                }
                Err(e) if e.kind() == io::ErrorKind::NotFound => {}
                Err(e) => return Err(ioerr(&p, e)),
            }
            let mut file = File::create_new(&p).map_err(|e| ioerr(&p, e))?;
            let mut value = [0; 16];
            SystemRandom::new().fill(&mut value).map_err(|_| {
                DegaussError::unsupported("shared games cache", "cannot create source generation")
            })?;
            file.write_all(&value)
                .and_then(|_| file.sync_all())
                .and_then(|_| guard.sync_all())
                .map_err(|e| ioerr(&p, e))?;
            value
        };
        Ok(Some(Self {
            dir: dir.into(),
            ticket,
        }))
    }
    pub(super) fn publish(
        &mut self,
        c: &Catalogue,
        sources: &BTreeMap<String, String>,
        stop: &AtomicBool,
        accept: impl FnMut() -> bool,
    ) -> Result<bool> {
        self.publish_observed(c, sources, stop, || {}, accept)
    }
    pub(super) fn publish_observed(
        &self,
        c: &Catalogue,
        sources: &BTreeMap<String, String>,
        stop: &AtomicBool,
        staged: impl FnOnce(),
        mut accept: impl FnMut() -> bool,
    ) -> Result<bool> {
        let writer = writer_lock_file(&self.dir)?;
        if !search_lock(&writer, &self.dir.join(WRITER), stop)?
            || !current(&self.dir, &self.ticket)?
        {
            return Ok(false);
        }
        let p = self.dir.join(PART);
        remove_if_present(&p)?;
        let mut file = File::create_new(&p).map_err(|e| ioerr(&p, e))?;
        let outcome = (|| {
            file.write_all(&self.ticket)
                .and_then(|_| file.write_all(MAGIC))
                .and_then(|_| file.write_all(&[FORMAT]))
                .map_err(|e| ioerr(&p, e))?;
            staged();
            let wire = DiskData {
                sources: Cow::Borrowed(sources),
                export_sources: Cow::Borrowed(c.export_sources()),
                entries: Cow::Borrowed(&c.entries),
                notices: Cow::Borrowed(&c.notices),
                providers: c
                    .providers
                    .iter()
                    .map(|(id, (_, digest))| (id.clone(), *digest))
                    .collect(),
                descriptors: Cow::Borrowed(&c.descriptors),
                names: c.names,
                mra_filenames: c.mra_filenames,
            };
            // Postcard erases the OS error from Write. Keep it at the file
            // boundary, and check cancellation per buffer rather than per field.
            let mut sink = SearchWriter {
                file: &mut file,
                stop,
                error: None,
            };
            let written = {
                let mut stream = BufWriter::with_capacity(128 * 1024, &mut sink);
                match postcard::to_io(&wire, &mut stream) {
                    Ok(w) => w.flush().map_err(|e| ioerr(&p, e)),
                    Err(e) => Err(DegaussError::unsupported(
                        "writing shared games cache",
                        e.to_string(),
                    )),
                }
            };
            if stop.load(Ordering::Relaxed) {
                return Ok(false);
            }
            if let Some(e) = sink.error {
                return Err(ioerr(&p, e));
            }
            written?;
            file.sync_all().map_err(|e| ioerr(&p, e))?;
            let guard = File::open(&self.dir).map_err(|e| ioerr(&self.dir, e))?;
            // Looking up games can wait on another drive. Do it without the
            // system writers' lock, and repeat if we had to wait after checking.
            loop {
                if stop.load(Ordering::Relaxed) || !current(&self.dir, &self.ticket)? || !accept() {
                    return Ok(false);
                }
                match guard.try_lock() {
                    Ok(()) => break,
                    Err(std::fs::TryLockError::WouldBlock) => {
                        if !search_lock(&guard, &self.dir, stop)? {
                            return Ok(false);
                        }
                        guard.unlock().map_err(|e| ioerr(&self.dir, e))?;
                    }
                    Err(std::fs::TryLockError::Error(e))
                        if e.kind() == io::ErrorKind::Interrupted => {}
                    Err(std::fs::TryLockError::Error(e)) => return Err(ioerr(&self.dir, e)),
                }
            }
            // A system rebuilt during validation must win over this staged list.
            if stop.load(Ordering::Relaxed) || !current(&self.dir, &self.ticket)? {
                return Ok(false);
            }
            let dest = self.dir.join(FILE);
            std::fs::rename(&p, &dest).map_err(|e| ioerr(&dest, e))?;
            guard.sync_all().map_err(|e| ioerr(&self.dir, e))?;
            Ok(true)
        })();
        if !matches!(outcome, Ok(true)) {
            if let Err(e) = remove_if_present(&p) {
                crate::note(&format!("search cache cleanup: {e}"));
            }
        }
        outcome
    }
}

struct SearchWriter<'a, W> {
    file: &'a mut W,
    stop: &'a AtomicBool,
    error: Option<io::Error>,
}
impl<W: Write> Write for SearchWriter<'_, W> {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        loop {
            if self.stop.load(Ordering::Relaxed) {
                return Err(io::Error::other("cancelled"));
            }
            match self.file.write(bytes) {
                Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                Err(e) => {
                    let kind = e.kind();
                    self.error = Some(e);
                    return Err(kind.into());
                }
                written => return written,
            }
        }
    }
    fn flush(&mut self) -> io::Result<()> {
        self.file.flush()
    }
}

pub(super) fn open(
    req: &Request,
    observed: &Observations,
    stop: &AtomicBool,
) -> Result<Option<Catalogue>> {
    open_before_acceptance(req, observed, stop, || {})
}
pub(super) fn open_before_acceptance(
    req: &Request,
    observed: &Observations,
    stop: &AtomicBool,
    before_lock: impl FnOnce(),
) -> Result<Option<Catalogue>> {
    let Some(expected) = generation(&req.cache_dir)? else {
        return Ok(None);
    };
    let path = req.cache_dir.join(FILE);
    let Some(mut file) = open_optional(&path)? else {
        return Ok(None);
    };
    let mut header = [0; 21];
    file.read_exact(&mut header).map_err(|e| {
        if e.kind() == io::ErrorKind::UnexpectedEof {
            DegaussError::malformed(
                "shared games cache",
                &path,
                "incomplete header; rebuild a system list to replace it",
            )
        } else {
            ioerr(&path, e)
        }
    })?;
    if &header[16..20] != MAGIC {
        return Err(DegaussError::malformed(
            "shared games cache",
            &path,
            "invalid header; rebuild a system list to replace it",
        ));
    }
    if header[20] != FORMAT || header[..16] != expected {
        return Ok(None);
    }
    let mut buf = Vec::new();
    file.read_to_end(&mut buf).map_err(|e| ioerr(&path, e))?;
    let d: DiskData = postcard::from_bytes(&buf).map_err(|e| {
        DegaussError::malformed(
            "shared games cache",
            &path,
            format!("{e}; rebuild a system list to replace it"),
        )
    })?;
    drop(buf);
    if d.sources.as_ref() != &observed.durable {
        return Ok(None);
    }
    let mut providers = BTreeMap::new();
    let mut pack_error = None;
    for (id, expected_pack) in d.providers {
        let (src, root) = req
            .sources
            .iter()
            .find(|s| s.id == id)
            .and_then(|s| s.pack.as_ref().map(|root| (s, root)))
            .ok_or_else(|| {
                DegaussError::malformed("shared games cache", &path, "unknown artwork source")
            })?;
        match prepared_provider(req, src, root, content_id) {
            Ok(provider) if provider.1 == expected_pack => {
                providers.insert(id, provider);
            }
            Ok(_) => return Ok(None),
            Err(error) => {
                pack_error = Some(error);
                break;
            }
        }
    }
    let marks = crate::history::Played::load(&req.cache_dir.with_file_name("last-played.toml"));
    let mut entries = d.entries.into_owned();
    for e in &mut entries {
        if stop.load(Ordering::Relaxed) {
            return Ok(None);
        }
        e.played = marks.as_ref().is_ok_and(|m| {
            matches!(&e.row.kind,Kind::Play(l) if m.contains(&e.system,l))
                || e.aliases.iter().any(|l| m.contains(&e.system, l))
        });
    }
    before_lock();
    {
        let Some(_guard) = search_directory(&req.cache_dir, stop)? else {
            return Ok(None);
        };
        if !current(&req.cache_dir, &expected)? {
            return Ok(None);
        }
    }
    if let Some(error) = pack_error {
        // The system-index reader reports Pack failures per system and keeps
        // healthy systems available. Do not substitute another artwork source.
        crate::note(&format!("rechecking indexed artwork source: {error}"));
        return Ok(None);
    }
    let mut c = Catalogue {
        entries,
        providers,
        notices: d.notices.into_owned(),
        descriptors: d.descriptors.into_owned(),
        durable_sources: d.sources.into_owned(),
        saved_export_sources: Some(d.export_sources.into_owned()),
        disk_ticket: Some(expected),
        names: d.names,
        mra_filenames: d.mra_filenames,
        played_error: marks.err().map(|e| e.to_string()),
        ..Default::default()
    };
    c.omitted = c.notices.values().flatten().cloned().collect();
    if c.names != req.names || c.mra_filenames != req.mra_filenames {
        c.present_names(req.names, req.mra_filenames);
    }
    // Reconstruct names before accepting the snapshot. Validate external
    // shortcuts after any wait/projection and the source ticket last.
    let mut shortcuts = Ok(true);
    for list in c.descriptors.values() {
        shortcuts = descriptors_match(list, stop);
        if !matches!(&shortcuts, Ok(true)) {
            break;
        }
    }
    let final_observation = req.observations(stop);
    if stop.load(Ordering::Relaxed)
        || c.durable_sources != final_observation.durable
        || !current(&req.cache_dir, &expected)?
    {
        return Ok(None);
    }
    if !shortcuts? {
        return Ok(None);
    }
    c.signatures = final_observation.live;
    Ok(Some(c))
}

#[cfg(test)]
mod writer_tests {
    use super::*;

    #[test]
    fn an_interrupted_buffer_flush_that_succeeds_is_not_a_save_failure() {
        struct OnceInterrupted {
            attempts: usize,
            bytes: Vec<u8>,
        }
        impl Write for OnceInterrupted {
            fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
                self.attempts += 1;
                if self.attempts == 1 {
                    return Err(io::ErrorKind::Interrupted.into());
                }
                self.bytes.write(bytes)
            }
            fn flush(&mut self) -> io::Result<()> {
                Ok(())
            }
        }
        let mut device = OnceInterrupted {
            attempts: 0,
            bytes: Vec::new(),
        };
        let stop = AtomicBool::new(false);
        let mut sink = SearchWriter {
            file: &mut device,
            stop: &stop,
            error: None,
        };
        {
            let mut buffered = BufWriter::new(&mut sink);
            buffered.write_all(b"complete catalogue").unwrap();
            buffered.flush().unwrap();
        }
        assert!(
            sink.error.is_none(),
            "successful retry must not discard the stage"
        );
        assert_eq!(device.bytes, b"complete catalogue");
        assert_eq!(device.attempts, 2);
    }
}
