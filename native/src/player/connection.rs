//! Keeping playback going over an unreliable connection: the mpv network
//! options each kind of stream gets, reopening a live channel whose stream
//! ended, and the "Reconnecting…" status shown meanwhile.

use std::time::{Duration, Instant};

/// How long to keep reopening a live channel before giving up.
const GIVE_UP_AFTER: Duration = Duration::from_secs(120);
/// Time between reopen attempts, counted from the start of each.
const RETRY_EVERY: Duration = Duration::from_secs(5);
/// Right after a reopen, mpv still reports the old stream's end for a moment.
const SETTLE: Duration = Duration::from_secs(1);
/// A reopened stream has to play this long before the outage counts as over,
/// so one that keeps dying straight away still reaches `GIVE_UP_AFTER`.
const STABLE_AFTER: Duration = Duration::from_secs(10);

/// Waits shorter than this aren't worth a message.
const SHOW_STALL_AFTER: Duration = Duration::from_millis(500);
/// No data for this long means the connection is gone, not just slow.
const NO_DATA_AFTER: Duration = Duration::from_secs(2);

/// mpv properties to set before loading `url`. All of them are set on every
/// load, because mpv keeps them from one file to the next.
///
/// ffmpeg waits 0, 1, 3, 7, 15… s between reconnect attempts and gives up
/// once the wait would exceed `reconnect_delay_max` (mpv's default, 7, is
/// about 11 s in all; 120 is about two minutes).
pub fn load_options(url: &str, live: bool, live_buffer_secs: u32) -> Vec<(&'static str, String)> {
    let hls = url.contains(".m3u8");
    let reconnect = if live {
        // `LiveReopen` takes over after this, on a steadier schedule.
        "reconnect_streamed=1,reconnect_delay_max=7"
    } else if hls {
        // An in-progress recording is a playlist plus many small requests.
        // One failed playlist refresh ends playback for good unless opening
        // is retried too, and the DVR's playlist can't be seeked, so
        // reopening it would start again from the beginning. Not used
        // elsewhere: it also delays the error for an unreachable server.
        "reconnect_streamed=1,reconnect_on_network_error=1,reconnect_delay_max=120"
    } else {
        "reconnect_streamed=1,reconnect_delay_max=120"
    };
    let buffer = if live { live_buffer_secs } else { 0 };
    vec![
        // Where a playlist with no end marker starts — see `Player::load_url`.
        (
            "demuxer-lavf-o",
            if live { "" } else { "live_start_index=0" }.to_string(),
        ),
        ("stream-lavf-o", reconnect.to_string()),
        // A connection can also die silently; this is how long until it's
        // treated as dropped. A live stream has no reason to go quiet.
        (
            "network-timeout",
            if live { "15" } else { "30" }.to_string(),
        ),
        // Live TV arrives only as fast as it airs, so the only way to have
        // anything in hand is to start (and restart) that far behind.
        (
            "cache-pause-initial",
            if buffer > 0 { "yes" } else { "no" }.to_string(),
        ),
        ("cache-pause-wait", buffer.max(1).to_string()),
    ]
}

#[derive(Debug, PartialEq, Eq)]
pub enum Step {
    Nothing,
    /// Load the channel again.
    Reopen,
    /// It's been down too long; close playback with an error.
    GiveUp,
}

/// Decides when to reopen a live channel whose stream ended. A channel that
/// never started playing isn't retried: that's a failed tune, reported as is.
#[derive(Default)]
pub struct LiveReopen {
    played: bool,
    last_position: Option<f64>,
    /// The stream ended or failed, and hasn't been reopened since.
    ended: bool,
    lost_since: Option<Instant>,
    attempted_at: Option<Instant>,
    good_since: Option<Instant>,
}

impl LiveReopen {
    /// Call every frame. `failed`: mpv reported a load/playback error since
    /// the last call. `position`/`eof` must be the current file's.
    pub fn tick(&mut self, now: Instant, position: Option<f64>, eof: bool, failed: bool) -> Step {
        let since = |t: Option<Instant>| t.map(|t| now.duration_since(t));
        let settling = since(self.attempted_at).is_some_and(|d| d < SETTLE);

        let moved = position.is_some() && position != self.last_position;
        self.last_position = position;
        if failed || (eof && !settling) {
            self.ended = true;
        } else if moved && !eof && !settling {
            self.played = true;
            self.ended = false;
            if self.lost_since.is_some() {
                let good_since = *self.good_since.get_or_insert(now);
                if now.duration_since(good_since) >= STABLE_AFTER {
                    self.lost_since = None;
                    self.attempted_at = None;
                    self.good_since = None;
                }
            }
        }

        if !self.ended || !self.played {
            return Step::Nothing;
        }
        self.good_since = None;
        let lost_since = *self.lost_since.get_or_insert(now);
        if now.duration_since(lost_since) >= GIVE_UP_AFTER {
            return Step::GiveUp;
        }
        if since(self.attempted_at).is_some_and(|d| d < RETRY_EVERY) {
            return Step::Nothing;
        }
        self.attempted_at = Some(now);
        self.ended = false;
        Step::Reopen
    }

    /// Whether an error now belongs to an outage rather than a failed tune.
    pub fn has_played(&self) -> bool {
        self.played
    }

    pub fn reconnecting(&self) -> bool {
        self.lost_since.is_some() && self.good_since.is_none()
    }
}

/// Turns mpv's cache state into the message shown over the video.
#[derive(Default)]
pub struct StallWatch {
    waiting_since: Option<Instant>,
    no_data_since: Option<Instant>,
    buffered_until: Option<f64>,
}

impl StallWatch {
    /// `waiting`: playback is held up for data (not paused by the user).
    /// `buffered_until`: see `Player::buffered_until`.
    pub fn tick(
        &mut self,
        now: Instant,
        waiting: bool,
        buffered_until: Option<f64>,
        percent: i64,
    ) -> Option<String> {
        if !waiting {
            *self = Self::default();
            return None;
        }
        let waited = now.duration_since(*self.waiting_since.get_or_insert(now));
        if buffered_until != self.buffered_until {
            self.buffered_until = buffered_until;
            self.no_data_since = None;
        } else {
            let since = *self.no_data_since.get_or_insert(now);
            if now.duration_since(since) >= NO_DATA_AFTER {
                return Some("Reconnecting…".to_string());
            }
        }
        (waited >= SHOW_STALL_AFTER).then(|| format!("Buffering… {}%", percent.clamp(0, 100)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(t0: Instant, secs: f64) -> Instant {
        t0 + Duration::from_secs_f64(secs)
    }

    #[test]
    fn failed_tune_is_not_retried() {
        let mut r = LiveReopen::default();
        let t0 = Instant::now();
        assert_eq!(r.tick(t0, None, false, true), Step::Nothing);
        assert!(!r.has_played() && !r.reconnecting());
    }

    #[test]
    fn reopens_then_recovers() {
        let mut r = LiveReopen::default();
        let t0 = Instant::now();
        r.tick(t0, Some(1.0), false, false);
        assert_eq!(r.tick(at(t0, 1.0), Some(2.0), true, false), Step::Reopen);
        assert!(r.reconnecting());
        // The old stream's end, still showing for a moment.
        assert_eq!(r.tick(at(t0, 1.2), Some(2.0), true, false), Step::Nothing);
        // The reopen itself fails: wait, then try again.
        assert_eq!(r.tick(at(t0, 1.3), None, false, true), Step::Nothing);
        assert_eq!(r.tick(at(t0, 5.0), None, false, false), Step::Nothing);
        assert_eq!(r.tick(at(t0, 6.1), None, false, false), Step::Reopen);
        r.tick(at(t0, 8.0), Some(0.1), false, false);
        assert!(!r.reconnecting());
        r.tick(at(t0, 19.0), Some(11.0), false, false);
        // A later outage gets its own full allowance.
        assert_eq!(r.tick(at(t0, 200.0), Some(12.0), true, false), Step::Reopen);
    }

    #[test]
    fn gives_up_even_if_it_briefly_plays() {
        let mut r = LiveReopen::default();
        let t0 = Instant::now();
        r.tick(t0, Some(1.0), false, false);
        let mut gave_up = None;
        for i in 1..200 {
            let t = i as f64;
            // Plays a second out of every six.
            let playing = i % 6 == 3;
            let pos = playing.then_some(t);
            if r.tick(at(t0, t), pos, !playing, false) == Step::GiveUp {
                gave_up = Some(i);
                break;
            }
        }
        assert!(
            gave_up.is_some_and(|i| (120..130).contains(&i)),
            "{gave_up:?}"
        );
    }

    #[test]
    fn stall_messages() {
        let mut s = StallWatch::default();
        let t0 = Instant::now();
        assert_eq!(s.tick(t0, true, Some(5.0), 0), None);
        assert_eq!(
            s.tick(at(t0, 1.0), true, Some(5.0), 0).unwrap(),
            "Buffering… 0%"
        );
        assert_eq!(
            s.tick(at(t0, 3.1), true, Some(5.0), 0).unwrap(),
            "Reconnecting…"
        );
        assert_eq!(
            s.tick(at(t0, 3.2), true, Some(5.4), 40).unwrap(),
            "Buffering… 40%"
        );
        assert_eq!(s.tick(at(t0, 4.0), false, Some(6.0), 100), None);
    }

    /// Plays a live URL through a real (headless) mpv with the same options
    /// and reopen logic as the app, to check recovery against a server that
    /// drops the connection:
    /// `LIVE_URL=… LIVE_SECS=40 cargo test live_reopen_with_mpv -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn live_reopen_with_mpv() {
        use crate::player::{self, mpv_sys};
        let url = std::env::var("LIVE_URL").expect("LIVE_URL");
        let env = |k: &str, d: u32| {
            std::env::var(k)
                .ok()
                .and_then(|v| v.parse().ok())
                .unwrap_or(d)
        };
        let (secs, buffer) = (env("LIVE_SECS", 40), env("LIVE_BUFFER", 0));
        let api = mpv_sys::library().unwrap();
        unsafe {
            let h = (api.create)();
            for (k, v) in [("vo", "null"), ("ao", "null"), ("keep-open", "yes")] {
                player::set_option(api, h, k, v);
            }
            assert!((api.initialize)(h) >= 0);
            player::load(api, h, &url, true, buffer);
            let (mut reopen, mut stall) = (LiveReopen::default(), StallWatch::default());
            let (t0, mut last, mut reopens) = (Instant::now(), None, 0);
            while t0.elapsed() < Duration::from_secs(secs as u64) {
                let failed = player::drain_events(api, h).is_some();
                let eof = player::get_flag(api, h, "eof-reached").unwrap_or(false);
                let pos = player::get_double(api, h, "time-pos");
                let step = reopen.tick(Instant::now(), pos, eof, failed);
                if step == Step::Reopen {
                    reopens += 1;
                    player::load(api, h, &url, true, buffer);
                }
                let waiting = player::get_flag(api, h, "paused-for-cache").unwrap_or(false);
                let until = player::get_double(api, h, "demuxer-cache-time");
                let pct = player::get_int64(api, h, "cache-buffering-state").unwrap_or(0);
                let mut msg = stall.tick(Instant::now(), waiting, until, pct);
                if reopen.reconnecting() {
                    msg = Some("Reconnecting…".into());
                }
                let kind = msg.map(|m| m.split(' ').next().unwrap_or_default().to_string());
                if kind != last || step != Step::Nothing {
                    println!(
                        "{:5.1}s pos={pos:?} {step:?} {kind:?}",
                        t0.elapsed().as_secs_f64()
                    );
                    last = kind;
                }
                std::thread::sleep(Duration::from_millis(50));
            }
            println!("reopens={reopens}");
            (api.terminate_destroy)(h);
            assert!(reopen.has_played() && !reopen.reconnecting() && last.is_none());
        }
    }
}
