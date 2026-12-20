#![cfg(feature = "tower")]

use std::convert::Infallible;
use std::future::{Ready, ready};
use std::pin::Pin;
use std::task::{Context, Poll, Waker};

use http::header::CONTENT_TYPE;
use http::{Request, Response};
use httpprio::tower::{
    PRIORITY_HEADER_NAME, PriorityLayer, ResponsePriorityPolicy, from_headers,
    set_response_priority,
};
use httpprio::{Priority, PriorityDelta, Urgency};
use tower_layer::Layer;
use tower_service::Service;

fn block_on<F: std::future::Future>(fut: F) -> F::Output {
    let waker = Waker::noop();
    let mut cx = Context::from_waker(waker);
    let mut fut = Box::pin(fut);
    loop {
        if let Poll::Ready(out) = Pin::as_mut(&mut fut).poll(&mut cx) {
            return out;
        }
    }
}

#[derive(Clone)]
struct FnService<F>(F);

impl<F> Service<Request<()>> for FnService<F>
where
    F: FnMut(Request<()>) -> Response<String>,
{
    type Response = Response<String>;
    type Error = Infallible;
    type Future = Ready<Result<Response<String>, Infallible>>;

    fn poll_ready(&mut self, _cx: &mut Context<'_>) -> Poll<Result<(), Self::Error>> {
        Poll::Ready(Ok(()))
    }

    fn call(&mut self, req: Request<()>) -> Self::Future {
        ready(Ok((self.0)(req)))
    }
}

#[test]
fn middleware_extracts_priority_and_emits_content_type_override() {
    let mut svc = PriorityLayer::new()
        .response_policy(ResponsePriorityPolicy::ByContentTypeOverride)
        .layer(FnService(|req: Request<()>| {
            let prio = *req.extensions().get::<Priority>().unwrap();
            let delta = *req.extensions().get::<PriorityDelta>().unwrap();
            assert_eq!(prio.urgency(), Urgency::new(5).unwrap());
            assert!(prio.incremental());
            assert_eq!(delta.urgency, Some(Urgency::new(5).unwrap()));
            assert_eq!(delta.incremental, Some(true));

            Response::builder()
                .header(CONTENT_TYPE, "text/html; charset=utf-8")
                .body("<h1>Hello</h1>".into())
                .unwrap()
        }));

    let req = Request::builder()
        .header(PRIORITY_HEADER_NAME, "u=5, i")
        .body(())
        .unwrap();

    let res = block_on(svc.call(req)).unwrap();
    // Client sent u=5, i; HTML target is u=0, i -> minimal override is "u=0"
    assert_eq!(
        res.headers()
            .get(&PRIORITY_HEADER_NAME)
            .unwrap()
            .to_str()
            .unwrap(),
        "u=0"
    );
}

#[test]
fn middleware_preserves_handler_explicit_priority_header() {
    let mut svc = PriorityLayer::new()
        .response_policy(ResponsePriorityPolicy::ByContentTypeCanonical)
        .layer(FnService(|_req: Request<()>| {
            let mut res = Response::builder()
                .header(CONTENT_TYPE, "image/png")
                .body(String::new())
                .unwrap();
            set_response_priority(res.headers_mut(), Priority::new(Urgency::HIGHEST, false));
            res
        }));

    let res = block_on(svc.call(Request::new(()))).unwrap();
    assert_eq!(
        res.headers()
            .get(&PRIORITY_HEADER_NAME)
            .unwrap()
            .to_str()
            .unwrap(),
        "u=0"
    );
}

#[test]
fn middleware_canonical_policy_and_from_headers_helper() {
    let mut svc = PriorityLayer::new()
        .response_policy(ResponsePriorityPolicy::ByContentTypeCanonical)
        .layer(FnService(|_req: Request<()>| {
            Response::builder()
                .header(CONTENT_TYPE, "text/css")
                .body("body{}".into())
                .unwrap()
        }));

    let res = block_on(svc.call(Request::new(()))).unwrap();
    assert_eq!(
        res.headers()
            .get(&PRIORITY_HEADER_NAME)
            .unwrap()
            .to_str()
            .unwrap(),
        "u=1"
    );

    let mut map = http::HeaderMap::new();
    map.append(PRIORITY_HEADER_NAME, "u=2".parse().unwrap());
    map.append(PRIORITY_HEADER_NAME, "i".parse().unwrap());
    let parsed = from_headers(&map);
    assert_eq!(parsed, Priority::new(Urgency::new(2).unwrap(), true));
}
