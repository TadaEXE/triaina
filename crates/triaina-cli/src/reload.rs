//! Poll the exact bytes seen by the compiler, including imports and missing files.
//! Two consecutive stable samples coalesce editor saves and atomic replacements.
use super::{Host, Result, Simulation, compile_file, record};
use std::{
    collections::{BTreeMap, hash_map::DefaultHasher},
    fs,
    hash::{Hash, Hasher},
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

pub const POLL: Duration = Duration::from_millis(150);

#[derive(Default)]
pub struct Files(BTreeMap<PathBuf, Option<u64>>);

fn fingerprint(bytes: &[u8]) -> u64 {
    let mut hasher = DefaultHasher::new();
    bytes.hash(&mut hasher);
    hasher.finish()
}

impl Files {
    pub fn read(&mut self, path: &Path) -> Result<String> {
        let bytes = fs::read(path);
        self.0
            .insert(path.to_owned(), bytes.as_ref().ok().map(|b| fingerprint(b)));
        let bytes = bytes.map_err(|e| format!("{}: {e}", path.display()))?;
        String::from_utf8(bytes).map_err(|e| format!("{}: {e}", path.display()))
    }
}

pub struct Reload {
    entry: String,
    files: Files,
    next: Option<Instant>,
    dirty: bool,
    pub diagnostic: Option<String>,
}

impl Reload {
    pub fn new(entry: String, files: Files) -> Self {
        Self {
            entry,
            files,
            next: None,
            dirty: false,
            diagnostic: None,
        }
    }

    pub fn watching(&self) -> bool {
        self.next.is_some()
    }

    pub fn toggle(&mut self) -> &'static str {
        if self.watching() {
            self.next = None;
            "Watch off"
        } else {
            self.next = Some(Instant::now());
            "Watch on · monitoring source and imports"
        }
    }

    pub fn poll(&mut self, now: Instant) -> bool {
        if !self.next.is_some_and(|at| at <= now) {
            return false;
        }
        self.next = Some(now + POLL);
        let mut changed = false;
        for (path, previous) in &mut self.files.0 {
            let current = fs::read(path).ok().map(|b| fingerprint(&b));
            if current != *previous {
                *previous = current;
                changed = true;
            }
        }
        let ready = self.dirty && !changed;
        self.dirty = changed;
        ready
    }
}

impl Host {
    /// Build a replacement independently. Old driver spans must keep referring
    /// to the old workspace until the new circuit and scheduled inputs are valid.
    pub fn reload(&mut self) -> Result<()> {
        self.reload.dirty = false;
        let mut files = Files::default();
        let result = self.replace(&mut files);
        match &result {
            Ok(()) => {
                self.reload.files = files;
                self.reload.diagnostic = None;
            }
            Err(e) => {
                // Keep watching the last good graph and newly discovered paths.
                self.reload.files.0.extend(files.0);
                self.reload.diagnostic = Some(e.clone());
            }
        }
        result
    }

    fn replace(&mut self, files: &mut Files) -> Result<()> {
        let (ws, mut program) = compile_file(&self.reload.entry, files)?;
        let circuit = program
            .benches
            .remove(&self.bench)
            .ok_or_else(|| format!("Bench '{}' no longer exists", self.bench))?;
        let sim = Simulation::new(circuit);
        let mut events = BTreeMap::new();
        for (tick, text) in &self.schedule {
            let event =
                record(&sim, text).map_err(|e| format!("Scheduled input at tick {tick}: {e}"))?;
            events.entry(*tick).or_insert_with(Vec::new).push(event);
        }
        self.ws = ws;
        self.sim = sim;
        self.events = events;
        self.previous.clear();
        self.faults.clear();
        self.last_start = None;
        Ok(())
    }
}
