//! Sounds the client played lately. The `play_sound` hook runs inside the sound engine with no
//! game at hand, so it only records here and modules read the log on their tick.

use std::sync::Mutex;

/// One sound: the client tick it played on, its event id and where.
#[derive(Clone, Debug)]
pub struct Heard {
    pub tick: u64,
    pub id: String,
    pub pos: [f64; 3],
}

static LOG: Mutex<Vec<Heard>> = Mutex::new(Vec::new());

/// Ticks a sound stays in the log.
const KEEP: u64 = 40;

/// `play_sound`: keep the sound for a couple of seconds.
pub fn record(id: &str, pos: [f64; 3]) {
    let tick = super::local::now_tick();
    let mut log = LOG.lock().unwrap_or_else(|e| e.into_inner());
    log.retain(|h| tick.saturating_sub(h.tick) <= KEEP);
    log.push(Heard { tick, id: id.to_owned(), pos });
}

/// Sounds with event id `id` heard on or after client tick `since`.
pub fn heard_since(id: &str, since: u64) -> Vec<Heard> {
    let log = LOG.lock().unwrap_or_else(|e| e.into_inner());
    log.iter().filter(|h| h.tick >= since && h.id == id).cloned().collect()
}
