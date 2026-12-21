//! Garbage collection on a timer.
//!
//! Servo leaves collection to SpiderMonkey's allocation triggers, and every plugin frame runs in
//! its own script thread with its own heap. A frame that rebuilds its HTML every second, or
//! parses the combat feed, piles up garbage that is never collected: in a soak (tools/overlay-soak.py)
//! the overlay grew from 660 MB to 1.2 GB in 30 minutes, and a full collection every 2 minutes
//! kept it flat. Firefox collects on idle timers of its own; Servo has none.
//!
//! The only way to ask Servo for a full collection is `navigator.servo.garbageCollectAllContexts()`,
//! which Servo gives only to privileged pages. Exposing it everywhere would hand plugin frames
//! Servo's preferences too, so the host keeps one privileged page of its own: `axidps-gc://gc/`, a
//! blank page in a hidden webview of its own that only the host scripts. The scheme serves that
//! one URL, and only as a top-level page: a plugin frame can't load it into an iframe or fetch it.

use std::future::Future;
use std::pin::Pin;
use std::time::Duration;

use content_security_policy::Destination;
use http::HeaderValue;
use http::header::CONTENT_TYPE;
use servo::protocol_handler::{
    DoneChannel, FetchContext, HttpStatus, ProtocolHandler, Request, ResourceFetchTiming, Response,
    ResponseBody,
};

pub const SCHEME: &str = "axidps-gc";
/// The page, as Servo matches privileged URLs: exactly this.
pub const URL: &str = "axidps-gc://gc/";
/// What the host runs in the page.
pub const COLLECT: &str = "navigator.servo.garbageCollectAllContexts()";
/// How often. A collection stops each script thread for a few milliseconds; once a minute keeps
/// garbage to what a minute makes.
pub const EVERY: Duration = Duration::from_secs(60);

/// The interval: `AXIDPS_GC_SECS` (0 turns it off, for comparing in a soak), else `EVERY`.
pub fn every() -> Option<Duration> {
    match std::env::var("AXIDPS_GC_SECS")
        .ok()
        .and_then(|s| s.parse::<u64>().ok())
    {
        Some(0) => None,
        Some(s) => Some(Duration::from_secs(s)),
        None => Some(EVERY),
    }
}

pub struct GcScheme;

/// Whether a load gets the page: the one URL, as a top-level document.
fn serves(url: &url::Url, dest: Destination) -> bool {
    url.as_str() == URL && dest == Destination::Document
}

impl ProtocolHandler for GcScheme {
    fn privileged_paths(&self) -> &'static [&'static str] {
        &["//gc/"]
    }

    fn load<'a>(
        &'a self,
        request: &'a mut Request,
        _done_chan: &mut DoneChannel,
        _context: &FetchContext,
    ) -> Pin<Box<dyn Future<Output = Response> + Send + 'a>> {
        let url = request.current_url();
        let mut r = Response::new(url.clone(), ResourceFetchTiming::new(request.timing_type()));
        if serves(url.as_url(), request.destination) {
            r.headers
                .insert(CONTENT_TYPE, HeaderValue::from_static("text/html"));
            *r.body.lock() = ResponseBody::Done(b"<!doctype html><title>gc</title>".to_vec());
            r.status = HttpStatus::default();
        } else {
            println!("gc scheme: refused {url}");
            *r.body.lock() = ResponseBody::Done(Vec::new());
            r.status = HttpStatus::new_raw(403, b"Forbidden".to_vec());
        }
        Box::pin(std::future::ready(r))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_page_as_a_top_level_document() {
        let page = url::Url::parse(URL).unwrap();
        assert!(serves(&page, Destination::Document));
        assert!(!serves(&page, Destination::IFrame));
        assert!(!serves(&page, Destination::Frame));
        assert!(!serves(&page, Destination::None)); // fetch
        assert!(!serves(&page, Destination::Script));
        for other in [
            "axidps-gc://gc/x",
            "axidps-gc://gc/?a",
            "axidps-gc://other/",
            "axidps-gc://gc/#f",
        ] {
            assert!(
                !serves(&url::Url::parse(other).unwrap(), Destination::Document),
                "{other}"
            );
        }
    }

    #[test]
    fn the_privileged_path_makes_the_page_url() {
        let paths = GcScheme.privileged_paths();
        assert_eq!(paths.len(), 1);
        assert_eq!(format!("{SCHEME}:{}", paths[0]), URL);
    }
}
