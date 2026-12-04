//! Traffic: every adapter's byte counters are read each second; the
//! difference is the speed. Today's totals add the differences up from
//! local midnight and are saved in the `traffic` document now and then, so
//! a restart of the service (or the PC) keeps them.
//!
//! The public IP is asked of an outside DNS service, and only on request.

use std::collections::{HashMap, VecDeque};
use std::net::{IpAddr, SocketAddr};
use std::sync::{Arc, Mutex, Weak};
use std::time::{Duration, UNIX_EPOCH};

use matools_host::Host;
use matools_netlogic::dns::RecordType;
use matools_protocol::dns::LookupStatus;
use matools_protocol::traffic::{
    AdapterSample, AdapterTraffic, HISTORY, PublicIpReply, SAMPLE_EVERY_MS, Speeds, TrafficSample,
    TrafficState,
};
use matools_protocol::{ErrorReply, Event};
use serde::{Deserialize, Serialize};
use tokio::time::Instant;

use crate::Service;

pub(crate) const SAMPLE_EVERY: Duration = Duration::from_millis(SAMPLE_EVERY_MS);
/// Samples between saves of today's totals: once a minute.
const SAVE_EVERY: u32 = 60;
const DOCUMENT: &str = "traffic";

/// Where the public IP is asked: OpenDNS answers `myip.opendns.com` with
/// the asker's address; Google's name servers answer a TXT question.
const OPENDNS: (IpAddr, &str, RecordType) = (
    IpAddr::V4(std::net::Ipv4Addr::new(208, 67, 222, 222)),
    "myip.opendns.com",
    RecordType::A,
);
const GOOGLE: (IpAddr, &str, RecordType) = (
    IpAddr::V4(std::net::Ipv4Addr::new(216, 239, 32, 10)),
    "o-o.myaddr.l.google.com",
    RecordType::Txt,
);

#[derive(Default)]
pub(crate) struct State {
    tracker: Mutex<Tracker>,
}

#[derive(Default)]
struct Tracker {
    /// Local days since 1970; totals count from this day's midnight.
    day: i64,
    /// By adapter id.
    adapters: HashMap<String, Track>,
    /// Adapter ids in Windows' order, as last read.
    order: Vec<String>,
    last_at: Option<Instant>,
    unsaved: u32,
}

#[derive(Default)]
struct Track {
    last: Option<(u64, u64)>,
    today: (u64, u64),
    history: VecDeque<Speeds>,
}

impl Track {
    fn sample(&self, adapter_id: &str) -> AdapterSample {
        AdapterSample {
            adapter_id: adapter_id.to_string(),
            now: self.history.back().copied(),
            received_today: self.today.0,
            sent_today: self.today.1,
        }
    }
}

/// The `traffic` document: today's totals by adapter id.
#[derive(Serialize, Deserialize)]
struct Saved {
    version: u32,
    day: i64,
    totals: HashMap<String, (u64, u64)>,
}

pub(crate) fn state(service: &Service) -> TrafficState {
    let tracker = service.traffic.tracker.lock().expect("traffic");
    TrafficState {
        adapters: tracker
            .order
            .iter()
            .filter_map(|id| {
                let track = tracker.adapters.get(id)?;
                Some(AdapterTraffic {
                    sample: track.sample(id),
                    history: track.history.iter().copied().collect(),
                })
            })
            .collect(),
    }
}

/// Samples every second and publishes [`Event::TrafficSample`]. Stops when
/// the service is dropped.
pub(crate) fn watch(service: &Arc<Service>) {
    load(service);
    let service: Weak<Service> = Arc::downgrade(service);
    tokio::spawn(async move {
        let mut ticks = tokio::time::interval(SAMPLE_EVERY);
        loop {
            ticks.tick().await;
            let Some(service) = service.upgrade() else {
                return;
            };
            if let Some(sample) = sample(&service).await {
                service.publish(Event::TrafficSample(sample));
            }
        }
    });
}

async fn sample(service: &Service) -> Option<TrafficSample> {
    let host = service.host_handle();
    let counters = match tokio::task::spawn_blocking(move || host.byte_counters()).await {
        Ok(Ok(counters)) => counters,
        Ok(Err(error)) => {
            tracing::warn!(%error, "could not read the adapters' counters");
            return None;
        }
        Err(_) => return None,
    };
    let today = local_day(service.host());
    let now = Instant::now();
    let (sample, save) = {
        let mut tracker = service.traffic.tracker.lock().expect("traffic");
        if tracker.day != today {
            tracker.day = today;
            for track in tracker.adapters.values_mut() {
                track.today = (0, 0);
            }
        }
        let seconds = tracker
            .last_at
            .map(|at| now.duration_since(at).as_secs_f64())
            .filter(|s| *s > 0.0)
            .unwrap_or(SAMPLE_EVERY.as_secs_f64());
        tracker.last_at = Some(now);
        tracker.order = counters.iter().map(|c| c.adapter_id.clone()).collect();
        for counter in &counters {
            let track = tracker
                .adapters
                .entry(counter.adapter_id.clone())
                .or_default();
            let now = (counter.received, counter.sent);
            if let Some(last) = track.last {
                // Counters start again from zero when Windows resets them.
                let grown = |now: u64, before: u64| now.checked_sub(before).unwrap_or(now);
                let received = grown(now.0, last.0);
                let sent = grown(now.1, last.1);
                track.today.0 += received;
                track.today.1 += sent;
                if track.history.len() == HISTORY {
                    track.history.pop_front();
                }
                track.history.push_back(Speeds {
                    received_bps: received as f64 * 8.0 / seconds,
                    sent_bps: sent as f64 * 8.0 / seconds,
                });
            }
            track.last = Some(now);
        }
        tracker.unsaved += 1;
        let save = (tracker.unsaved >= SAVE_EVERY).then(|| {
            tracker.unsaved = 0;
            saved(&tracker)
        });
        let sample = TrafficSample {
            adapters: tracker
                .order
                .iter()
                .map(|id| tracker.adapters[id].sample(id))
                .collect(),
        };
        (sample, save)
    };
    if let Some(saved) = save {
        let host = service.host_handle();
        let contents = serde_json::to_string(&saved).expect("traffic document");
        let _ = tokio::task::spawn_blocking(move || {
            if let Err(error) = host.save(DOCUMENT, &contents) {
                tracing::warn!(%error, "today's traffic totals could not be saved");
            }
        })
        .await;
    }
    Some(sample)
}

/// Saves today's totals now: when the service stops.
pub(crate) fn save_now(service: &Service) {
    let saved = {
        let tracker = service.traffic.tracker.lock().expect("traffic");
        if tracker.last_at.is_none() {
            return; // never sampled: nothing new to keep
        }
        saved(&tracker)
    };
    let contents = serde_json::to_string(&saved).expect("traffic document");
    if let Err(error) = service.host().save(DOCUMENT, &contents) {
        tracing::warn!(%error, "today's traffic totals could not be saved");
    }
}

fn saved(tracker: &Tracker) -> Saved {
    Saved {
        version: 1,
        day: tracker.day,
        totals: tracker
            .adapters
            .iter()
            .map(|(id, track)| (id.clone(), track.today))
            .collect(),
    }
}

/// Picks up today's totals saved before, if they are today's.
fn load(service: &Service) {
    let today = local_day(service.host());
    let mut tracker = service.traffic.tracker.lock().expect("traffic");
    tracker.day = today;
    let saved = match service.host().load(DOCUMENT) {
        Ok(Some(contents)) => serde_json::from_str::<Saved>(&contents).ok(),
        Ok(None) => None,
        Err(error) => {
            tracing::warn!(%error, "today's traffic totals could not be read");
            None
        }
    };
    if let Some(saved) = saved.filter(|s| s.day == today) {
        for (id, today) in saved.totals {
            tracker.adapters.entry(id).or_default().today = today;
        }
    }
}

fn local_day(host: &dyn Host) -> i64 {
    let seconds = host
        .now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64);
    (seconds + i64::from(host.utc_offset_seconds())).div_euclid(86_400)
}

pub(crate) async fn public_ip(service: &Service) -> Result<PublicIpReply, ErrorReply> {
    for (server, name, kind) in [OPENDNS, GOOGLE] {
        let asked = super::dns::ask(service.host_handle(), server, name, kind).await;
        if asked.status != LookupStatus::Answer {
            continue;
        }
        let found = asked
            .records
            .iter()
            .find_map(|r| r.value.trim_matches('"').parse::<IpAddr>().ok());
        if let Some(address) = found {
            tracing::info!(via = %SocketAddr::new(server, 53), "public IP looked up");
            return Ok(PublicIpReply { address });
        }
    }
    Err(ErrorReply {
        code: "public_ip_unknown".into(),
        detail: "neither OpenDNS nor Google answered".into(),
    })
}
