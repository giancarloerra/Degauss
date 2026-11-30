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
const MAGIC: &[u8; 4] = b"DGEC";
const FORMAT: u8 = 1;
pub(super) type Ticket = [u8; 16];
pub(super) type Descriptors = BTreeMap<PathBuf, Option<[u8; 32]>>;

fn ioerr(path: &Path, e: io::Error) -> DegaussError {
    DegaussError::io("shared games cache", path, e)
}

fn locked(dir: &Path) -> Result<File> {
    let f = File::open(dir).map_err(|e| ioerr(dir, e))?;
    f.lock().map_err(|e| ioerr(dir, e))?;
    Ok(f)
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
    let saved = remove_if_present(&dir.join(FILE))?;
    let pending = remove_if_present(&dir.join(PART))?;
    if saved || pending {
        guard.sync_all().map_err(|e| ioerr(dir, e))?;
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
    providers: Vec<String>,
    descriptors: Cow<'a, BTreeMap<String, Descriptors>>,
    names: crate::name_display::GameNameDisplay,
    mra_filenames: bool,
}

pub(super) fn descriptor(path: &Path) -> Result<(String, [u8; 32])> {
    use sha2::{Digest, Sha256};
    let text = crate::favorites::read_mgl_text(path, "Explore MGL")?;
    let signature = Sha256::digest(text.as_bytes()).into();
    Ok((text, signature))
}

fn open_optional(p: &Path) -> Result<Option<File>> {
    match File::open(p) {
        Ok(f) => Ok(Some(f)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(ioerr(p, e)),
    }
}

fn matches_ticket(path: &Path, ticket: &Ticket) -> Result<bool> {
    let Some(mut f) = open_optional(path)? else {
        return Ok(false);
    };
    let mut id = [0; 16];
    match f.read_exact(&mut id) {
        Ok(()) => Ok(&id == ticket),
        Err(e) if e.kind() == io::ErrorKind::UnexpectedEof => Ok(false),
        Err(e) => Err(ioerr(path, e)),
    }
}

pub(super) fn current(dir: &Path, ticket: &Ticket) -> Result<bool> {
    matches_ticket(&dir.join(FILE), ticket)
}

pub(super) struct Pending {
    dir: PathBuf,
    pub(super) ticket: Ticket,
    file: File,
}
impl Pending {
    pub(super) fn begin(dir: &Path) -> Result<Self> {
        let _guard = locked(dir)?;
        let p = dir.join(PART);
        let mut ticket = [0; 16];
        SystemRandom::new().fill(&mut ticket).map_err(|_| {
            DegaussError::unsupported("shared games cache", "cannot create publication ticket")
        })?;
        remove_if_present(&p)?;
        let mut file = File::create_new(&p).map_err(|e| ioerr(&p, e))?;
        file.write_all(&ticket)
            .and_then(|_| file.write_all(MAGIC))
            .and_then(|_| file.write_all(&[FORMAT]))
            .map_err(|e| ioerr(&p, e))?;
        Ok(Self {
            dir: dir.into(),
            ticket,
            file,
        })
    }
    pub(super) fn publish(
        &mut self,
        c: &Catalogue,
        sources: &BTreeMap<String, String>,
        stop: &AtomicBool,
    ) -> Result<bool> {
        let p = self.dir.join(PART);
        let wire = DiskData {
            sources: Cow::Borrowed(sources),
            export_sources: Cow::Borrowed(c.export_sources()),
            entries: Cow::Borrowed(&c.entries),
            notices: Cow::Borrowed(&c.notices),
            providers: c.providers.keys().cloned().collect(),
            descriptors: Cow::Borrowed(&c.descriptors),
            names: c.names,
            mra_filenames: c.mra_filenames,
        };
        // Postcard erases the OS error from Write. Keep it at the file
        // boundary, and check cancellation per buffer rather than per field.
        let mut sink = SearchWriter {
            file: &mut self.file,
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
        self.file.sync_all().map_err(|e| ioerr(&p, e))?;
        let guard = locked(&self.dir)?;
        if stop.load(Ordering::Relaxed) || !matches_ticket(&p, &self.ticket)? {
            return Ok(false);
        }
        let dest = self.dir.join(FILE);
        std::fs::rename(&p, &dest).map_err(|e| ioerr(&dest, e))?;
        guard.sync_all().map_err(|e| ioerr(&self.dir, e))?;
        Ok(true)
    }
}
impl Drop for Pending {
    fn drop(&mut self) {
        let path = self.dir.join(PART);
        let cleanup = (|| -> Result<()> {
            let _guard = locked(&self.dir)?;
            if matches_ticket(&path, &self.ticket)? {
                remove_if_present(&path)?;
            }
            Ok(())
        })();
        if let Err(e) = cleanup {
            crate::note(&e.to_string());
        }
    }
}

struct SearchWriter<'a> {
    file: &'a mut File,
    stop: &'a AtomicBool,
    error: Option<io::Error>,
}
impl Write for SearchWriter<'_> {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        if self.stop.load(Ordering::Relaxed) {
            return Err(io::Error::other("cancelled"));
        }
        self.file.write(bytes).map_err(|e| {
            let kind = e.kind();
            self.error = Some(e);
            kind.into()
        })
    }
    fn flush(&mut self) -> io::Result<()> {
        self.file.flush()
    }
}

pub(super) fn open(
    req: &Request,
    live: &BTreeMap<String, String>,
    stop: &AtomicBool,
) -> Result<Option<Catalogue>> {
    let path = req.cache_dir.join(FILE);
    let Some(mut file) = open_optional(&path)? else {
        return Ok(None);
    };
    let mut header = [0; 21];
    file.read_exact(&mut header).map_err(|e| ioerr(&path, e))?;
    if &header[16..20] != MAGIC {
        return Err(DegaussError::malformed(
            "shared games cache",
            &path,
            "invalid header; rebuild a system list to replace it",
        ));
    }
    if header[20] != FORMAT {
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
    if d.sources.as_ref() != &req.durable_signatures(stop) {
        return Ok(None);
    }
    for list in d.descriptors.values() {
        for (p, old) in list {
            if stop.load(Ordering::Relaxed) {
                return Ok(None);
            }
            let current = match descriptor(p) {
                Ok((_, hash)) => Some(hash),
                Err(DegaussError::Io { source, .. })
                    if source.kind() == io::ErrorKind::NotFound =>
                {
                    None
                }
                Err(e) => return Err(e),
            };
            if current != *old {
                return Ok(None);
            }
        }
    }
    let mut providers = BTreeMap::new();
    for id in d.providers {
        let src = req
            .sources
            .iter()
            .find(|s| s.id == id)
            .and_then(|s| s.pack.as_ref().map(|root| (s, root)))
            .ok_or_else(|| {
                DegaussError::malformed("shared games cache", &path, "unknown artwork source")
            })?;
        providers.insert(id, prepared_provider(req, src.0, src.1)?);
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
    let ticket: Ticket = header[..16].try_into().expect("fixed-length header");
    let mut c = Catalogue {
        entries,
        providers,
        notices: d.notices.into_owned(),
        descriptors: d.descriptors.into_owned(),
        signatures: live.clone(),
        saved_export_sources: Some(d.export_sources.into_owned()),
        disk_ticket: Some(ticket),
        names: d.names,
        mra_filenames: d.mra_filenames,
        played_error: marks.err().map(|e| e.to_string()),
        ..Default::default()
    };
    c.omitted = c.notices.values().flatten().cloned().collect();
    if c.names != req.names || c.mra_filenames != req.mra_filenames {
        c.present_names(req.names, req.mra_filenames);
    }
    let _guard = locked(&req.cache_dir)?;
    Ok((!stop.load(Ordering::Relaxed) && current(&req.cache_dir, &ticket)?).then_some(c))
}
