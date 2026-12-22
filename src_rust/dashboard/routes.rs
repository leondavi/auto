//! URL → handler. Embedded front-end assets plus the JSON API.

use super::api;
use super::http::{Request, Response};
use super::State;
use crate::history;

/// The single-page app, embedded at build time (no CDN, works offline).
const ASSETS: &[(&str, &str, &str)] = &[
    (
        "/",
        "text/html; charset=utf-8",
        include_str!("assets/index.html"),
    ),
    (
        "/assets/app.css",
        "text/css; charset=utf-8",
        include_str!("assets/app.css"),
    ),
    (
        "/assets/views.css",
        "text/css; charset=utf-8",
        include_str!("assets/views.css"),
    ),
    (
        "/assets/app.js",
        "text/javascript; charset=utf-8",
        include_str!("assets/app.js"),
    ),
    (
        "/assets/theme.js",
        "text/javascript; charset=utf-8",
        include_str!("assets/theme.js"),
    ),
    (
        "/assets/ui.js",
        "text/javascript; charset=utf-8",
        include_str!("assets/ui.js"),
    ),
    (
        "/assets/metrics.js",
        "text/javascript; charset=utf-8",
        include_str!("assets/metrics.js"),
    ),
    (
        "/assets/views-overview.js",
        "text/javascript; charset=utf-8",
        include_str!("assets/views-overview.js"),
    ),
    (
        "/assets/views-list.js",
        "text/javascript; charset=utf-8",
        include_str!("assets/views-list.js"),
    ),
    (
        "/assets/views-chain.js",
        "text/javascript; charset=utf-8",
        include_str!("assets/views-chain.js"),
    ),
    (
        "/assets/views-run.js",
        "text/javascript; charset=utf-8",
        include_str!("assets/views-run.js"),
    ),
    (
        "/assets/views-timers.js",
        "text/javascript; charset=utf-8",
        include_str!("assets/views-timers.js"),
    ),
    (
        "/assets/views-handover.js",
        "text/javascript; charset=utf-8",
        include_str!("assets/views-handover.js"),
    ),
    (
        "/assets/handover.css",
        "text/css; charset=utf-8",
        include_str!("assets/handover.css"),
    ),
    (
        "/assets/chain.css",
        "text/css; charset=utf-8",
        include_str!("assets/chain.css"),
    ),
    (
        "/assets/compare.css",
        "text/css; charset=utf-8",
        include_str!("assets/compare.css"),
    ),
    (
        "/assets/icons.js",
        "text/javascript; charset=utf-8",
        include_str!("assets/icons.js"),
    ),
    (
        "/assets/views-kat.js",
        "text/javascript; charset=utf-8",
        include_str!("assets/views-kat.js"),
    ),
    (
        "/assets/views-compare.js",
        "text/javascript; charset=utf-8",
        include_str!("assets/views-compare.js"),
    ),
    (
        "/assets/logo.svg",
        "image/svg+xml",
        include_str!("../../assets/logo.svg"),
    ),
    (
        "/favicon.svg",
        "image/svg+xml",
        include_str!("../../assets/logo.svg"),
    ),
];

/// Route a request (already parsed and host-checked).
pub fn route(req: &Request, state: &State) -> Response {
    let path = req.path.as_str();
    if let Some((_, mime, body)) = ASSETS
        .iter()
        .find(|(p, _, _)| *p == path || (*p == "/" && path == "/index.html"))
    {
        return Response::new(200, mime, body.as_bytes().to_vec());
    }
    if path == "/favicon.ico" {
        return Response::new(204, "text/plain", Vec::new());
    }
    let segments: Vec<&str> = path.trim_start_matches('/').split('/').collect();
    match segments.as_slice() {
        ["api", "health"] => Response::json(200, &api::health(state)),
        ["api", "runs"] => Response::json(200, &api::runs(state)),
        ["api", "runs", id] => match (history::valid_id(id), api::run(state, id)) {
            (false, _) => Response::error(400, "bad_id", "invalid run id"),
            (true, Some(v)) => Response::json(200, &v),
            (true, None) => Response::error(
                404,
                "not_found",
                "run not found (history keeps the newest 500 runs)",
            ),
        },
        ["api", "runs", id, "kat"] | ["api", "runs", id, "kat", "fresh"] => {
            let look_again = segments.len() == 5;
            match (history::valid_id(id), api::kat(state, id, look_again)) {
                (false, _) => Response::error(400, "bad_id", "invalid run id"),
                (true, Some(v)) => Response::json(200, &v),
                (true, None) => {
                    Response::error(404, "not_found", "no chain with this id in history")
                }
            }
        }
        ["api", "runs", id, "raw"] => {
            match history::record_path(&state.home, id).and_then(|p| std::fs::read(p).ok()) {
                Some(bytes) => Response::new(200, "application/json; charset=utf-8", bytes)
                    .with_header(
                        "Content-Disposition",
                        format!("attachment; filename=\"auto-run-{id}.json\""),
                    ),
                None => Response::error(404, "not_found", "run not found"),
            }
        }
        ["api", "handovers"] => Response::json(200, &api::handovers(state)),
        ["api", "handovers", id] => match (history::valid_id(id), api::handover(state, id)) {
            (false, _) => Response::error(400, "bad_id", "invalid handover id"),
            (true, Some(v)) => Response::json(200, &v),
            (true, None) => Response::error(
                404,
                "not_found",
                "handover not found (the dashboard keeps the newest 200)",
            ),
        },
        ["api", "timers"] => Response::json(200, &api::timers(state)),
        ["api", "timers", id] => match (history::valid_id(id), api::timer(state, id)) {
            (false, _) => Response::error(400, "bad_id", "invalid timer id"),
            (true, Some(v)) => Response::json(200, &v),
            (true, None) => Response::error(404, "not_found", "timer not found"),
        },
        ["api", "flows"] => Response::json(200, &api::flows(&state.home)),
        ["api", "agents"] => Response::json(200, &api::agents(&state.home)),
        ["api", ..] => Response::error(404, "not_found", "unknown API route"),
        _ => Response::text(404, "not found"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dashboard::http::Method;

    fn state() -> State {
        let home = std::env::temp_dir().join(format!("auto-routes-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&home);
        State::new(home, 7410)
    }

    fn get(path: &str) -> Request {
        Request {
            method: Method::Get,
            path: path.into(),
            headers: vec![("Host".into(), "127.0.0.1:7410".into())],
        }
    }

    #[test]
    fn serves_assets_and_api() {
        let s = state();
        let r = route(&get("/"), &s);
        assert_eq!(
            (r.status, r.content_type),
            (200, "text/html; charset=utf-8")
        );
        assert_eq!(
            route(&get("/assets/app.js"), &s).content_type,
            "text/javascript; charset=utf-8"
        );
        assert_eq!(
            route(&get("/assets/theme.js"), &s).content_type,
            "text/javascript; charset=utf-8"
        );
        assert_eq!(
            route(&get("/assets/logo.svg"), &s).content_type,
            "image/svg+xml"
        );
        let health: serde_json::Value =
            serde_json::from_slice(&route(&get("/api/health"), &s).body).unwrap();
        assert_eq!(health["app"], "auto");
        let runs: serde_json::Value =
            serde_json::from_slice(&route(&get("/api/runs"), &s).body).unwrap();
        assert!(runs["runs"].is_array());
        let hos: serde_json::Value =
            serde_json::from_slice(&route(&get("/api/handovers"), &s).body).unwrap();
        assert!(hos["handovers"].is_array());
        assert_eq!(
            route(&get("/assets/views-handover.js"), &s).content_type,
            "text/javascript; charset=utf-8"
        );
        assert_eq!(
            route(&get("/assets/handover.css"), &s).content_type,
            "text/css; charset=utf-8"
        );
        for js in ["icons", "views-kat", "views-compare"] {
            let r = route(&get(&format!("/assets/{js}.js")), &s);
            assert_eq!(
                (r.status, r.content_type),
                (200, "text/javascript; charset=utf-8")
            );
        }
        for css in ["chain", "compare"] {
            assert_eq!(route(&get(&format!("/assets/{css}.css")), &s).status, 200);
        }
        // Every script and stylesheet the page loads is served.
        let index = include_str!("assets/index.html");
        for part in index.split('"').filter(|p| p.starts_with("/assets/")) {
            assert_eq!(route(&get(part), &s).status, 200, "{part}");
        }
        // And every module a script imports.
        for (_, _, body) in ASSETS.iter().filter(|(p, _, _)| p.ends_with(".js")) {
            for module in body.split("from \"./").skip(1) {
                let name = module.split('"').next().unwrap();
                let path = format!("/assets/{name}");
                assert_eq!(route(&get(&path), &s).status, 200, "{path}");
            }
        }
    }

    #[test]
    fn serves_timers_read_only() {
        let s = state();
        let list = route(&get("/api/timers"), &s);
        assert_eq!(list.status, 200);
        assert!(String::from_utf8_lossy(&list.body).contains("\"timers\""));
        assert_eq!(
            route(&get("/api/timers/20261222-000000-0000000-0000"), &s).status,
            404
        );
        assert_eq!(route(&get("/api/timers/a.json"), &s).status, 400);
        assert_eq!(route(&get("/assets/views-timers.js"), &s).status, 200);
    }

    #[test]
    fn rejects_bad_ids_and_unknown_paths() {
        let s = state();
        assert_eq!(route(&get("/api/runs/..%2f..%2fetc"), &s).status, 400);
        assert_eq!(route(&get("/api/runs/a.json"), &s).status, 400);
        assert_eq!(
            route(&get("/api/runs/20250101-000000-0000000-0000"), &s).status,
            404
        );
        assert_eq!(route(&get("/api/handovers/..%2fx"), &s).status, 400);
        assert_eq!(route(&get("/api/handovers/a.json"), &s).status, 400);
        assert_eq!(
            route(&get("/api/handovers/20250101-000000-0000000-0000"), &s).status,
            404
        );
        assert_eq!(route(&get("/api/runs/..%2fx/kat"), &s).status, 400);
        assert_eq!(
            route(&get("/api/runs/20250101-000000-0000000-0000/kat"), &s).status,
            404
        );
        assert_eq!(
            route(&get("/api/runs/20250101-000000-0000000-0000/kat/fresh"), &s).status,
            404
        );
        assert_eq!(route(&get("/api/nope"), &s).status, 404);
        assert_eq!(route(&get("/etc/passwd"), &s).status, 404);
    }
}
