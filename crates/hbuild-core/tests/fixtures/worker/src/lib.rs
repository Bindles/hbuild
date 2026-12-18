//! Test fixture worker for the hbuild-core swap test.
//! The test copies this crate to a temp dir and rewrites the body text.

use hotreload::{Request, Response};

fn app(_request: Request) -> Response {
    Response::text(200, "hbuild fixture A")
}

hotreload::export_handler!(app);
