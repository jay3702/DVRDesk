//! Keeps cached DVR data current from the DVR's change feed
//! (`api::events`) instead of polling: events mark a kind of data stale,
//! and `RefreshSchedule` turns a burst of them into one refetch per kind.
//! `App` owns the subscription and does the actual fetching.

use std::collections::HashMap;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Refresh {
    /// `/dvr/jobs` — the guide's scheduled/recording markers and the
    /// in-progress file ids behind Watch Live / Play Recording.
    Jobs,
    /// `/dvr/rules` — passes.
    Rules,
    /// `/dvr/programs` — per-program recorded/recording status. Normally
    /// patched in place from `programs.set`; refetched whole only after a
    /// (re)connect.
    Programs,
    /// Recording lists: Recent, TV Shows, Movies, Search.
    Files,
}

impl Refresh {
    pub const ALL: [Refresh; 4] = [
        Refresh::Jobs,
        Refresh::Rules,
        Refresh::Programs,
        Refresh::Files,
    ];

    /// Wait this long after the first event of a burst before fetching, so
    /// the rest of the burst lands in the same fetch.
    fn delay(self) -> Duration {
        match self {
            Refresh::Files => Duration::from_secs(3),
            _ => Duration::from_secs(1),
        }
    }

    /// And never fetch more often than this, however steady the events.
    /// Recording lists are the expensive ones (full library listings).
    fn min_interval(self) -> Duration {
        match self {
            Refresh::Files => Duration::from_secs(15),
            _ => Duration::from_secs(3),
        }
    }
}

/// Which cached data an event makes stale. `programs.set` isn't here: it
/// carries its new value and is applied directly.
pub fn stale_after(event_kind: &str) -> &'static [Refresh] {
    match event_kind {
        // A new connection: anything may have changed while disconnected.
        "hello" => &Refresh::ALL,
        "jobs.created" | "jobs.updated" | "jobs.deleted" => &[Refresh::Jobs],
        "rules.created" | "rules.updated" | "rules.deleted" => &[Refresh::Rules],
        "files.created" | "files.updated" | "files.deleted" => &[Refresh::Files],
        _ => &[],
    }
}

#[derive(Default)]
pub struct RefreshSchedule {
    due: HashMap<Refresh, Instant>,
    last_run: HashMap<Refresh, Instant>,
}

impl RefreshSchedule {
    pub fn request(&mut self, kind: Refresh, now: Instant) {
        let mut at = now + kind.delay();
        if let Some(last) = self.last_run.get(&kind) {
            at = at.max(*last + kind.min_interval());
        }
        // Already scheduled: keep the earlier time, so a steady stream of
        // events can't keep pushing the fetch back indefinitely.
        self.due.entry(kind).or_insert(at);
    }

    /// Kinds due by `now`, removed from the schedule and recorded as run.
    pub fn take_due(&mut self, now: Instant) -> Vec<Refresh> {
        let ready: Vec<Refresh> = self
            .due
            .iter()
            .filter(|(_, at)| **at <= now)
            .map(|(kind, _)| *kind)
            .collect();
        for kind in &ready {
            self.due.remove(kind);
            self.last_run.insert(*kind, now);
        }
        ready
    }

    pub fn next_due(&self) -> Option<Instant> {
        self.due.values().min().copied()
    }

    pub fn clear(&mut self) {
        self.due.clear();
        self.last_run.clear();
    }
}

/// The running feed connection for one server; dropping it disconnects.
pub struct Subscription {
    pub server_id: String,
    /// The URL it connected to, so editing the active server's address in
    /// Settings (same id) reconnects too.
    pub server_url: String,
    pub handle: tokio::task::JoinHandle<()>,
}

impl Drop for Subscription {
    fn drop(&mut self) {
        self.handle.abort();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn burst_coalesces_into_one_fetch() {
        let mut s = RefreshSchedule::default();
        let t0 = Instant::now();
        s.request(Refresh::Jobs, t0);
        s.request(Refresh::Jobs, t0 + Duration::from_millis(500));
        assert!(s.take_due(t0 + Duration::from_millis(900)).is_empty());
        assert_eq!(s.take_due(t0 + Duration::from_secs(1)), vec![Refresh::Jobs]);
        assert!(s.take_due(t0 + Duration::from_secs(5)).is_empty());
    }

    #[test]
    fn steady_events_are_throttled() {
        let mut s = RefreshSchedule::default();
        let t0 = Instant::now();
        s.request(Refresh::Files, t0);
        let run = t0 + Duration::from_secs(3);
        assert_eq!(s.take_due(run), vec![Refresh::Files]);
        // Another event right after: held until 15s after the last fetch.
        s.request(Refresh::Files, run + Duration::from_secs(1));
        assert!(s.take_due(run + Duration::from_secs(14)).is_empty());
        assert_eq!(s.next_due(), Some(run + Duration::from_secs(15)));
        assert_eq!(
            s.take_due(run + Duration::from_secs(15)),
            vec![Refresh::Files]
        );
    }

    #[test]
    fn events_map_to_stale_data() {
        assert_eq!(stale_after("hello").len(), 4);
        assert_eq!(stale_after("jobs.updated"), &[Refresh::Jobs]);
        assert_eq!(stale_after("files.created"), &[Refresh::Files]);
        assert_eq!(stale_after("rules.deleted"), &[Refresh::Rules]);
        assert!(stale_after("activities.set").is_empty());
        assert!(stale_after("programs.set").is_empty());
    }
}
