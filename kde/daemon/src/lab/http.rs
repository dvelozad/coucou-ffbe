//! One GET against Mission Control, and nothing else: no redirects, a bounded
//! body, one timeout, and no proxy.
//!
//! `coucou_core::net::client` follows up to ten redirects, which the brief
//! forbids: a configured dashboard that answers `302` could send the daemon to
//! a host the user never named. `reqwest` is already a workspace dependency
//! (coucou-core uses it); asking for it directly is what lets this module build
//! a client with `Policy::none()`. See kde/work/lab.REPORT.md, Request 2.
//!
//! Every failure — a bad address, no route, a non-2xx answer, a redirect, a body
//! that is not JSON, a server too slow — is `None`. The caller keeps its last
//! good answer and marks itself unreachable; nothing is logged with data in it.

use std::time::Duration;

use serde_json::Value;

/// The dashboard is on this machine or in the tailnet: five seconds is the
/// brief's budget and short enough that a poll never overlaps the next one.
pub const TIMEOUT: Duration = Duration::from_secs(5);
/// `/api/state` is tens of kilobytes; this is a ceiling, not a target.
const MAX_BODY: usize = 2 * 1024 * 1024;

pub struct Http {
    timeout: Duration,
}

impl Http {
    pub fn new(timeout: Duration) -> Self {
        Http { timeout }
    }

    /// `GET {base}/{path}` as JSON. `base` is one of the configured addresses;
    /// `path` is always a constant of this module, never anything a dashboard
    /// sent. The base is normalised (http/https only, no credentials, loopback
    /// spelled 127.0.0.1) exactly as `coucou_core` normalises a model server.
    pub async fn get(&self, base: &str, path: &str) -> Option<Value> {
        let base = coucou_core::net::normalise_server_url(base).ok()?;
        let url = reqwest::Url::parse(&coucou_core::net::join(&base, path)).ok()?;
        // Loopback and tailnet addresses are private: a system proxy would see
        // them and usually fail the request.
        let client = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .connect_timeout(self.timeout)
            .timeout(self.timeout)
            .no_proxy()
            .build()
            .ok()?;
        let response = client.get(url).header("accept", "application/json").send().await.ok()?;
        // `Policy::none()` hands the 3xx back instead of following it, so this
        // is where "no redirects" is enforced.
        if response.status().is_redirection() || !response.status().is_success() {
            return None;
        }
        let body = coucou_core::net::read_capped(response, MAX_BODY).await.ok()?;
        serde_json::from_slice(&body).ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_production_budget_is_the_briefs_five_seconds() {
        assert_eq!(TIMEOUT, Duration::from_secs(5));
    }

    #[tokio::test]
    async fn an_address_that_is_not_http_is_refused_before_any_request() {
        let http = Http::new(Duration::from_millis(50));
        for base in ["file:///etc/passwd", "ftp://127.0.0.1:8811", "http://user:pw@127.0.0.1:8811", ""] {
            assert!(http.get(base, "api/state").await.is_none(), "{base}");
        }
    }
}
