//! counter-worker: the hot half. Pure logic over JSON. Edit this file and the
//! running counter-host answers from the new generation.

use hbuild_json::export_json;
use serde_json::{json, Value};

fn handle(method: &str, body: Value) -> Result<Value, String> {
    match method {
        "value" => {
            let count = body.get("count").and_then(Value::as_i64).unwrap_or(0);
            Ok(json!({ "text": format!("count is {count} (worker v1)") }))
        }
        "greet" => {
            let name = body.get("name").and_then(Value::as_str).unwrap_or("friend");
            Ok(json!({ "text": format!("hello {name}! (worker v1)") }))
        }
        other => Err(format!("unknown method `{other}`")),
    }
}

export_json!(handle);
