//! Tiny fixture worker for hbuild-cli tests.

use hotreload::{Request, Response};

fn app(_request: Request) -> Response {
    Response::text(200, "hbuild mini A")
}

hotreload::export_handler!(app);
