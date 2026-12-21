use std::collections::HashMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{SyncSender, sync_channel};
use std::sync::{Arc, Mutex, OnceLock};

use anyhow::{Context, Result};

use crate::Converter;

/// Identifies one conversion result.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct CacheKey(blake3::Hash);

impl CacheKey {
    pub fn new(converter: &dyn Converter, input: &[u8]) -> Self {
        Self::for_version(converter.id(), converter.version(), input)
    }

    /// Streams `parts` directly into the BLAKE3 hasher without concatenating into a temporary buffer.
    pub fn from_parts(converter: &dyn Converter, parts: &[&[u8]]) -> Self {
        let mut h = blake3::Hasher::new();
        h.update(converter.id().as_bytes());
        h.update(&[0]);
        h.update(&converter.version().to_le_bytes());
        for part in parts {
            h.update(part);
        }
        CacheKey(h.finalize())
    }

    /// The same key for callers that consume their conversion in memory.
    pub fn for_version(id: &str, version: u32, input: &[u8]) -> Self {
        let mut h = blake3::Hasher::new();
        h.update(id.as_bytes());
        h.update(&[0]);
        h.update(&version.to_le_bytes());
        h.update(input);
        CacheKey(h.finalize())
    }

    /// The raw digest identifying this conversion.
    pub fn as_bytes(&self) -> &[u8; 32] {
        self.0.as_bytes()
    }

    /// Reconstructs a key from its raw digest bytes.
    pub fn from_bytes(bytes: [u8; 32]) -> Self {
        CacheKey(blake3::Hash::from_bytes(bytes))
    }

    pub fn to_hex(&self) -> String {
        self.0.to_hex().to_string()
    }
}

const WRITER_QUEUE_CAP: usize = 512;
const PENDING_BYTES: usize = 32 << 20;

enum WriteJob {
    Entry {
        path: PathBuf,
        bytes: Arc<[u8]>,
        replace: bool,
    },
    Flush(SyncSender<()>),
}

#[derive(Debug, Default)]
struct Pending {
    entries: HashMap<PathBuf, Arc<[u8]>>,
    bytes: usize,
}

#[derive(Debug)]
struct CacheInner {
    root: PathBuf,
    pending: Arc<Mutex<Pending>>,
    writer: OnceLock<Option<SyncSender<WriteJob>>>,
}

impl CacheInner {
    fn new(root: PathBuf) -> Self {
        Self {
            root,
            pending: Arc::default(),
            writer: OnceLock::new(),
        }
    }
}

/// Content-addressed store under the user's cache directory.
#[derive(Debug, Clone)]
pub struct Cache {
    inner: Arc<CacheInner>,
}

impl Cache {
    /// Opens (creating) a cache at `root`. Refuses locations inside the repo.
    pub fn open(root: impl Into<PathBuf>) -> Result<Self> {
        let root = root.into();
        larp_core::ensure_outside_repo(&root)?;
        std::fs::create_dir_all(&root).with_context(|| format!("creating {}", root.display()))?;
        Ok(Cache {
            inner: Arc::new(CacheInner::new(root)),
        })
    }

    pub fn root(&self) -> &Path {
        &self.inner.root
    }

    pub fn path_for(&self, key: &CacheKey) -> PathBuf {
        let hex = key.to_hex();
        self.inner.root.join(&hex[..2]).join(&hex[2..])
    }

    /// Best-effort flush of background cache writes before exit without stalling indefinitely.
    pub fn flush(&self) {
        self.flush_for(std::time::Duration::from_secs(2));
    }

    fn flush_for(&self, timeout: std::time::Duration) {
        let Some(Some(sender)) = self.inner.writer.get() else {
            return;
        };
        let start = std::time::Instant::now();
        let (tx, rx) = sync_channel(1);
        let mut barrier = WriteJob::Flush(tx);
        loop {
            match sender.try_send(barrier) {
                Ok(()) => {
                    let _ = rx.recv_timeout(timeout.saturating_sub(start.elapsed()));
                    return;
                }
                Err(std::sync::mpsc::TrySendError::Disconnected(_)) => return,
                Err(std::sync::mpsc::TrySendError::Full(job)) => barrier = job,
            }
            if start.elapsed() >= timeout {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
    }

    /// Returns a cached value for `key` (pending in-memory write or disk read),
    /// or computes `(value, encoded_bytes)` once and returns `value` immediately
    /// while persisting `encoded_bytes` on a bounded background writer.
    pub fn get_or_insert_with<T>(
        &self,
        key: &CacheKey,
        decode: impl Fn(&[u8]) -> Option<T>,
        convert: impl FnOnce() -> Result<(T, Vec<u8>)>,
    ) -> Result<(T, bool)> {
        let path = self.path_for(key);
        let try_pending = || -> Option<T> {
            let arc = self
                .inner
                .pending
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .entries
                .get(&path)
                .cloned()?;
            decode(&arc)
        };
        let read_disk = || -> (Option<T>, bool) {
            match std::fs::read(&path) {
                Ok(bytes) => match decode(&bytes) {
                    Some(value) => (Some(value), false),
                    None => (None, true),
                },
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => (None, false),
                Err(_) => (None, true),
            }
        };
        {
            let _looking = larp_tracy::zone!("cache: look up");
            if let Some(value) = try_pending() {
                tracing::trace!(key = %key.to_hex(), "cache: pending hit");
                return Ok((value, true));
            }
            if let (Some(value), _) = read_disk() {
                tracing::trace!(key = %key.to_hex(), "cache: hit");
                return Ok((value, true));
            }
        }
        let flight = Flight::new(&path);
        let _guard = flight.lock().lock().unwrap_or_else(|e| e.into_inner());
        if let Some(value) = try_pending() {
            return Ok((value, true));
        }
        let (found, replace) = read_disk();
        if let Some(value) = found {
            return Ok((value, true));
        }
        let (value, output) = convert()?;
        self.enqueue_write(path.clone(), output, replace);
        Ok((value, false))
    }

    fn enqueue_write(&self, path: PathBuf, output: Vec<u8>, replace: bool) {
        let Some(sender) = self.inner.writer.get_or_init(|| spawn_writer(&self.inner)) else {
            let _ = write_entry_sync(&path, &output);
            return;
        };
        let mut pending = self.inner.pending.lock().unwrap_or_else(|e| e.into_inner());
        if pending.entries.contains_key(&path) {
            return;
        }
        if output.len() > PENDING_BYTES.saturating_sub(pending.bytes) {
            drop(pending);
            let _ = write_entry_sync(&path, &output);
            return;
        }
        let bytes: Arc<[u8]> = output.into();
        let job = WriteJob::Entry {
            path: path.clone(),
            bytes: bytes.clone(),
            replace,
        };
        match sender.try_send(job) {
            Ok(()) => {
                pending.bytes += bytes.len();
                pending.entries.insert(path, bytes);
            }
            Err(_) => {
                drop(pending);
                let _ = write_entry_sync(&path, &bytes);
            }
        }
    }

    /// Returns the cached output for `input`, converting it first if needed.
    pub fn get_or_convert(&self, converter: &dyn Converter, input: &[u8]) -> Result<PathBuf> {
        let looking = larp_tracy::zone!("cache: look up");
        let key = CacheKey::new(converter, input);
        let path = self.path_for(&key);
        let found = path.is_file();
        drop(looking);
        if found {
            tracing::trace!(converter = converter.id(), key = %key.to_hex(), "cache: hit");
            return Ok(path);
        }
        // Coalesce concurrent cold translations for the same key across threads.
        let flight = Flight::new(&path);
        let _guard = flight.lock().lock().unwrap_or_else(|e| e.into_inner());
        if path.is_file() {
            return Ok(path.clone());
        }
        let output = converter
            .convert(input)
            .with_context(|| format!("converter {} v{}", converter.id(), converter.version()))?;
        self.store(&key, &output)?;
        Ok(path.clone())
    }

    /// Atomically publish a completed conversion. The caller retains its output
    /// even on failure. Adapted from Whiskey v0.1.1 by @frizzynero (nerofrizzy),
    /// GPL-3.0-or-later.
    pub fn store(&self, key: &CacheKey, output: &[u8]) -> Result<()> {
        let path = self.path_for(key);
        let _zone = larp_tracy::zone!("cache: write");
        write_entry_sync(&path, output)
    }
}

fn spawn_writer(inner: &CacheInner) -> Option<SyncSender<WriteJob>> {
    let (sender, rx) = sync_channel(WRITER_QUEUE_CAP);
    let pending = Arc::clone(&inner.pending);
    std::thread::Builder::new()
        .name("hyperport-pipeline-cache".into())
        .spawn(move || {
            for job in rx {
                match job {
                    WriteJob::Entry {
                        path,
                        bytes,
                        replace,
                    } => {
                        if replace || !path.is_file() {
                            if let Err(e) = write_entry_sync(&path, &bytes) {
                                tracing::warn!(
                                    error = %e,
                                    path = %path.display(),
                                    "cache: background write failed"
                                );
                            }
                        }
                        let mut state = pending.lock().unwrap_or_else(|e| e.into_inner());
                        state.entries.remove(&path);
                        state.bytes = state.bytes.saturating_sub(bytes.len());
                    }
                    WriteJob::Flush(done) => {
                        let _ = done.send(());
                    }
                }
            }
        })
        .ok()?;
    Some(sender)
}

fn write_entry_sync(path: &Path, output: &[u8]) -> Result<()> {
    let dir = path.parent().expect("hashed path has a parent");
    std::fs::create_dir_all(dir)?;
    // Write-then-rename so readers never see partial output. Retry on stale `.tmp-*`.
    let tmp;
    let mut file = loop {
        let candidate = tempfile_in(dir);
        match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&candidate)
        {
            Ok(file) => {
                tmp = candidate;
                break file;
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e.into()),
        }
    };
    let written = file.write_all(output);
    drop(file);
    if let Err(error) = written.and_then(|()| std::fs::rename(&tmp, path)) {
        let _ = std::fs::remove_file(&tmp);
        // Windows can refuse replacement while another writer's result
        // is open for reading. Only identical contents settle that race.
        if !std::fs::read(path).is_ok_and(|bytes| bytes == output) {
            return Err(error.into());
        }
    }
    Ok(())
}

fn tempfile_in(dir: &Path) -> PathBuf {
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    dir.join(format!(".tmp-{}-{n}", std::process::id()))
}

type FlightMap = HashMap<PathBuf, Arc<Mutex<()>>>;

fn flights() -> &'static Mutex<FlightMap> {
    static FLIGHTS: OnceLock<Mutex<FlightMap>> = OnceLock::new();
    FLIGHTS.get_or_init(Mutex::default)
}

struct Flight<'a> {
    path: &'a Path,
    lock: Option<Arc<Mutex<()>>>,
}

impl<'a> Flight<'a> {
    fn new(path: &'a Path) -> Self {
        let mut active = flights().lock().unwrap_or_else(|e| e.into_inner());
        let lock = match active.get(path) {
            Some(lock) => Arc::clone(lock),
            None => Arc::clone(active.entry(path.to_path_buf()).or_default()),
        };
        Self {
            path,
            lock: Some(lock),
        }
    }

    fn lock(&self) -> &Mutex<()> {
        self.lock.as_deref().expect("live flight")
    }
}

impl Drop for Flight<'_> {
    fn drop(&mut self) {
        let mut active = flights().lock().unwrap_or_else(|e| e.into_inner());
        drop(self.lock.take());
        if active
            .get(self.path)
            .is_some_and(|lock| Arc::strong_count(lock) == 1)
        {
            active.remove(self.path);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Cache, CacheKey};
    use crate::Converter;
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicUsize, Ordering};

    /// Reverses its input, counting the runs; fails on an empty input.
    struct Reverse {
        id: &'static str,
        version: u32,
        runs: AtomicUsize,
    }

    impl Reverse {
        fn new(id: &'static str, version: u32) -> Self {
            Reverse {
                id,
                version,
                runs: AtomicUsize::new(0),
            }
        }

        fn runs(&self) -> usize {
            self.runs.load(Ordering::Relaxed)
        }
    }

    impl Converter for Reverse {
        fn id(&self) -> &'static str {
            self.id
        }

        fn version(&self) -> u32 {
            self.version
        }

        fn convert(&self, input: &[u8]) -> anyhow::Result<Vec<u8>> {
            self.runs.fetch_add(1, Ordering::Relaxed);
            anyhow::ensure!(!input.is_empty(), "nothing to reverse");
            Ok(input.iter().rev().copied().collect())
        }
    }

    /// A fresh cache root outside the source tree, removed when dropped.
    struct Scratch(PathBuf);

    impl Scratch {
        fn new(name: &str) -> Self {
            let dir =
                std::env::temp_dir().join(format!("larp-cache-{name}-{}", std::process::id()));
            std::fs::create_dir(&dir).unwrap();
            Scratch(dir)
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// Every file below `dir`, relative to it.
    fn files(dir: &Path) -> Vec<PathBuf> {
        let mut found = Vec::new();
        let mut pending = vec![dir.to_path_buf()];
        while let Some(next) = pending.pop() {
            for entry in std::fs::read_dir(&next).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    pending.push(path);
                } else {
                    found.push(path.strip_prefix(dir).unwrap().to_path_buf());
                }
            }
        }
        found
    }

    #[test]
    fn the_key_depends_on_the_converter_its_version_and_the_input() {
        let key = CacheKey::new(&Reverse::new("a", 1), b"input");
        assert_eq!(key, CacheKey::for_version("a", 1, b"input"));
        assert_eq!(key.0, blake3::hash(b"a\0\x01\0\0\0input"));
        assert_eq!(key, CacheKey::new(&Reverse::new("a", 1), b"input"));
        assert_ne!(key, CacheKey::new(&Reverse::new("b", 1), b"input"));
        assert_ne!(key, CacheKey::new(&Reverse::new("a", 2), b"input"));
        assert_ne!(key, CacheKey::new(&Reverse::new("a", 1), b"inpu"));
        // The id ends where the input begins.
        assert_ne!(
            CacheKey::new(&Reverse::new("ab", 1), b""),
            CacheKey::new(&Reverse::new("a", 1), b"b")
        );
        assert_eq!(key.to_hex().len(), 64);
    }

    #[test]
    fn failed_rename_cleans_up_and_the_next_store_can_publish() {
        let scratch = Scratch::new("rename");
        let cache = Cache::open(&scratch.0).unwrap();
        let reverse = Reverse::new("reverse", 1);
        let key = CacheKey::new(&reverse, b"input");
        let path = cache.path_for(&key);
        std::fs::create_dir_all(&path).unwrap();
        assert!(cache.get_or_convert(&reverse, b"input").is_err());
        assert!(files(&scratch.0).is_empty());
        std::fs::remove_dir(&path).unwrap();
        cache.store(&key, b"tupni").unwrap();
        assert_eq!(cache.get_or_convert(&reverse, b"input").unwrap(), path);
        assert_eq!(reverse.runs(), 1);
        assert_eq!(std::fs::read(path).unwrap(), b"tupni");
    }

    #[cfg(windows)]
    #[test]
    fn a_locked_destination_only_counts_as_published_for_identical_bytes() {
        use std::os::windows::fs::OpenOptionsExt;

        let scratch = Scratch::new("locked");
        let cache = Cache::open(&scratch.0).unwrap();
        let key = CacheKey::for_version("reverse", 1, b"input");
        cache.store(&key, b"tupni").unwrap();
        let path = cache.path_for(&key);
        let _reader = std::fs::OpenOptions::new()
            .read(true)
            .share_mode(1) // FILE_SHARE_READ without FILE_SHARE_DELETE
            .open(&path)
            .unwrap();
        cache.store(&key, b"tupni").unwrap();
        assert!(cache.store(&key, b"other").is_err());
        assert_eq!(std::fs::read(path).unwrap(), b"tupni");
        assert_eq!(files(&scratch.0).len(), 1);
    }

    #[test]
    fn an_output_is_stored_under_its_key_and_converted_once() {
        let scratch = Scratch::new("once");
        let cache = Cache::open(&scratch.0).unwrap();
        let reverse = Reverse::new("reverse", 1);

        let path = cache.get_or_convert(&reverse, b"abc").unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"cba");
        let hex = CacheKey::new(&reverse, b"abc").to_hex();
        assert_eq!(path, scratch.0.join(&hex[..2]).join(&hex[2..]));
        assert_eq!(path, cache.path_for(&CacheKey::new(&reverse, b"abc")));

        assert_eq!(cache.get_or_convert(&reverse, b"abc").unwrap(), path);
        assert_eq!(reverse.runs(), 1, "the second call is a hit");

        let other = cache.get_or_convert(&reverse, b"abd").unwrap();
        assert_ne!(other, path);
        assert_eq!(std::fs::read(&other).unwrap(), b"dba");
        // A new version converts again and leaves the old output alone.
        let newer = Reverse::new("reverse", 2);
        assert_ne!(cache.get_or_convert(&newer, b"abc").unwrap(), path);
        assert_eq!(newer.runs(), 1);
        assert_eq!(
            files(&scratch.0).len(),
            3,
            "outputs only, no temporary files"
        );
    }

    #[test]
    fn a_failed_conversion_stores_nothing_and_is_tried_again() {
        let scratch = Scratch::new("failed");
        let cache = Cache::open(&scratch.0).unwrap();
        let reverse = Reverse::new("reverse", 7);

        let error = cache.get_or_convert(&reverse, b"").unwrap_err();
        assert_eq!(
            format!("{error:#}"),
            "converter reverse v7: nothing to reverse"
        );
        assert!(cache.get_or_convert(&reverse, b"").is_err());
        assert_eq!(reverse.runs(), 2);
        assert_eq!(files(&scratch.0), Vec::<PathBuf>::new());
    }

    #[test]
    fn an_empty_output_is_a_hit_too() {
        struct Nothing(AtomicUsize);
        impl Converter for Nothing {
            fn id(&self) -> &'static str {
                "nothing"
            }
            fn version(&self) -> u32 {
                0
            }
            fn convert(&self, _: &[u8]) -> anyhow::Result<Vec<u8>> {
                self.0.fetch_add(1, Ordering::Relaxed);
                Ok(Vec::new())
            }
        }
        let scratch = Scratch::new("empty");
        let cache = Cache::open(&scratch.0).unwrap();
        let nothing = Nothing(AtomicUsize::new(0));
        let path = cache.get_or_convert(&nothing, b"x").unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"");
        assert_eq!(cache.get_or_convert(&nothing, b"x").unwrap(), path);
        assert_eq!(nothing.0.load(Ordering::Relaxed), 1);
    }

    #[test]
    fn threads_converting_the_same_input_all_get_the_whole_output() {
        let scratch = Scratch::new("threads");
        let cache = Cache::open(&scratch.0).unwrap();
        let reverse = Reverse::new("reverse", 1);
        let input: Vec<_> = (0..=255u8).cycle().take(1 << 16).collect();
        let expected: Vec<_> = input.iter().rev().copied().collect();
        let start = std::sync::Barrier::new(8);

        std::thread::scope(|scope| {
            for _ in 0..8 {
                scope.spawn(|| {
                    start.wait();
                    let path = cache.get_or_convert(&reverse, &input).unwrap();
                    assert_eq!(std::fs::read(path).unwrap(), expected);
                });
            }
        });
        assert_eq!(files(&scratch.0).len(), 1);
    }

    #[test]
    fn a_cache_inside_the_source_tree_is_refused_and_not_created() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("larp-cache-test-refused");
        assert!(Cache::open(&root).is_err());
        assert!(!root.exists());
    }
}
