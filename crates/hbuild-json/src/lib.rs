//! JSON worker adapter. Contract: SPEC 6.5.
//!
//! Worker:
//! ```ignore
//! use hbuild_json::export_json;
//! fn handle(method: &str, body: serde_json::Value) -> Result<serde_json::Value, String> { todo!() }
//! export_json!(handle);
//! ```
//! Host:
//! ```ignore
//! let worker = hbuild_json::JsonWorker::new(reloader.clone());
//! let out = worker.call("snapshot", &serde_json::json!({"x": 1}))?;
//! ```

pub use hotreload;
pub use serde_json;

use hotreload::{Request, Response};
use serde_json::Value;
use std::sync::Arc;

/// A 200 response with a JSON body.
pub fn json_ok(body: Vec<u8>) -> Response {
    let mut response = Response::new(200, body);
    response
        .headers
        .push(("content-type".to_string(), "application/json".to_string()));
    response
}

/// A 500 response with `{"error": "..."}`.
pub fn json_error(message: impl Into<String>) -> Response {
    let body = serde_json::json!({ "error": message.into() })
        .to_string()
        .into_bytes();
    let mut response = Response::new(500, body);
    response
        .headers
        .push(("content-type".to_string(), "application/json".to_string()));
    response
}

/// Export a JSON handler: `fn(&str, serde_json::Value) -> Result<serde_json::Value, String>`.
/// Wire: POST `/json/<method>`, JSON body; 200 + JSON on Ok, 500 + `{"error": "..."}` on Err.
#[macro_export]
macro_rules! export_json {
    ($handler:path) => {
        fn __hbuild_json_dispatch(
            request: $crate::hotreload::Request,
        ) -> $crate::hotreload::Response {
            let method = request
                .uri
                .strip_prefix("/json/")
                .unwrap_or_default()
                .to_string();
            let body: $crate::serde_json::Value =
                match $crate::serde_json::from_slice(&request.body) {
                    Ok(value) => value,
                    Err(error) => {
                        return $crate::json_error(format!("bad json body: {error}"));
                    }
                };
            match $handler(method.as_str(), body) {
                Ok(value) => match $crate::serde_json::to_vec(&value) {
                    Ok(bytes) => $crate::json_ok(bytes),
                    Err(error) => $crate::json_error(format!("encode response: {error}")),
                },
                Err(message) => $crate::json_error(message),
            }
        }

        $crate::hotreload::export_handler!(__hbuild_json_dispatch);
    };
}

/// Host-side caller for a JSON worker loaded in a `hotreload::Reloader`.
pub struct JsonWorker {
    reloader: Arc<hotreload::Reloader>,
}

impl JsonWorker {
    pub fn new(reloader: Arc<hotreload::Reloader>) -> Self {
        JsonWorker { reloader }
    }

    /// Call the current generation's handler. Non-200 or a bad body is `Err(text)`.
    pub fn call(&self, method: &str, body: &Value) -> Result<Value, String> {
        let mut request = Request::new("POST", format!("/json/{method}"));
        request.body = serde_json::to_vec(body).map_err(|e| format!("encode body: {e}"))?;
        request
            .headers
            .push(("content-type".to_string(), "application/json".to_string()));
        let response = self
            .reloader
            .handle(request)
            .map_err(|e| format!("worker call failed: {e}"))?;
        if response.status == 200 {
            serde_json::from_slice(&response.body).map_err(|e| format!("bad json response: {e}"))
        } else {
            let text = String::from_utf8_lossy(&response.body).to_string();
            let message = serde_json::from_slice::<Value>(&response.body)
                .ok()
                .and_then(|value| {
                    value
                        .get("error")
                        .and_then(|e| e.as_str())
                        .map(str::to_string)
                })
                .unwrap_or(text);
            Err(message)
        }
    }
}
