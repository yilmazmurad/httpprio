//! Optional Tower/Axum middleware for RFC 9218 `Priority` headers.
//!
//! Enabled via the `tower` crate feature.

use std::future::Future;
use std::pin::Pin;
use std::task::{Context, Poll};

use http::header::{CONTENT_TYPE, HeaderName, HeaderValue};
use http::{Request, Response};
use tower_layer::Layer;
use tower_service::Service;

use crate::priority::{Priority, PriorityDelta};

/// Typed `http::header::HeaderName` for `priority` (RFC 9218 Section 5).
pub const PRIORITY_HEADER_NAME: HeaderName = HeaderName::from_static("priority");

/// Controls how [`PriorityLayer`] populates the outgoing `Priority` response header.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum ResponsePriorityPolicy {
    /// Do not automatically add a response `Priority` header (handlers may still set one).
    #[default]
    None,
    /// Infer a response `Priority` header from the response's `Content-Type` header
    /// using [`Priority::for_content_type`], emitting only the minimal override delta
    /// against the client's request priority (RFC 9218 Section 7).
    ByContentTypeOverride,
    /// Infer a response `Priority` header from the response's `Content-Type` header
    /// and always emit its canonical form (when non-default).
    ByContentTypeCanonical,
}

/// Tower [`Layer`] that parses incoming RFC 9218 `Priority` request headers into
/// [`Priority`] and [`PriorityDelta`] request extensions, and optionally emits
/// response `Priority` hints for HTTP/2 & HTTP/3 proxies and CDNs.
#[derive(Debug, Clone, Copy, Default)]
pub struct PriorityLayer {
    response_policy: ResponsePriorityPolicy,
}

impl PriorityLayer {
    /// Creates a new `PriorityLayer` with [`ResponsePriorityPolicy::None`].
    #[must_use]
    pub const fn new() -> Self {
        Self {
            response_policy: ResponsePriorityPolicy::None,
        }
    }

    /// Configures automatic response `Priority` header generation.
    #[must_use]
    pub const fn response_policy(mut self, policy: ResponsePriorityPolicy) -> Self {
        self.response_policy = policy;
        self
    }
}

impl<S> Layer<S> for PriorityLayer {
    type Service = PriorityService<S>;

    fn layer(&self, inner: S) -> Self::Service {
        PriorityService {
            inner,
            response_policy: self.response_policy,
        }
    }
}

/// Tower [`Service`] produced by [`PriorityLayer`].
#[derive(Debug, Clone)]
pub struct PriorityService<S> {
    inner: S,
    response_policy: ResponsePriorityPolicy,
}

impl<S, ReqBody, ResBody> Service<Request<ReqBody>> for PriorityService<S>
where
    S: Service<Request<ReqBody>, Response = Response<ResBody>>,
{
    type Response = Response<ResBody>;
    type Error = S::Error;
    type Future = PriorityFuture<S::Future>;

    fn poll_ready(&mut self, cx: &mut Context<'_>) -> Poll<Result<(), Self::Error>> {
        self.inner.poll_ready(cx)
    }

    fn call(&mut self, mut req: Request<ReqBody>) -> Self::Future {
        let delta = delta_from_headers(req.headers());
        let client_priority = delta.resolve();

        req.extensions_mut().insert(delta);
        req.extensions_mut().insert(client_priority);

        PriorityFuture {
            inner: Box::pin(self.inner.call(req)),
            client_priority,
            response_policy: self.response_policy,
        }
    }
}

/// Future returned by [`PriorityService`].
pub struct PriorityFuture<F> {
    inner: Pin<Box<F>>,
    client_priority: Priority,
    response_policy: ResponsePriorityPolicy,
}

impl<F, ResBody, E> Future for PriorityFuture<F>
where
    F: Future<Output = Result<Response<ResBody>, E>>,
{
    type Output = Result<Response<ResBody>, E>;

    fn poll(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
        let mut res = match self.inner.as_mut().poll(cx) {
            Poll::Pending => return Poll::Pending,
            Poll::Ready(Ok(res)) => res,
            Poll::Ready(Err(err)) => return Poll::Ready(Err(err)),
        };

        if self.response_policy != ResponsePriorityPolicy::None
            && !res.headers().contains_key(&PRIORITY_HEADER_NAME)
        {
            if let Some(ct) = res
                .headers()
                .get(CONTENT_TYPE)
                .and_then(|v| v.to_str().ok())
            {
                let target = Priority::for_content_type(ct);
                let header_str = match self.response_policy {
                    ResponsePriorityPolicy::None => None,
                    ResponsePriorityPolicy::ByContentTypeOverride => {
                        target.to_override_header_value(self.client_priority)
                    }
                    ResponsePriorityPolicy::ByContentTypeCanonical => {
                        let s = target.to_header_value();
                        (!s.is_empty()).then_some(s)
                    }
                };
                if let Some(s) = header_str {
                    if let Ok(val) = HeaderValue::from_str(&s) {
                        res.headers_mut().insert(PRIORITY_HEADER_NAME, val);
                    }
                }
            }
        }

        Poll::Ready(Ok(res))
    }
}

/// Extracts a resolved [`Priority`] from an `http::HeaderMap`.
#[must_use]
pub fn from_headers(headers: &http::HeaderMap) -> Priority {
    delta_from_headers(headers).resolve()
}

/// Extracts a [`PriorityDelta`] from an `http::HeaderMap`.
#[must_use]
pub fn delta_from_headers(headers: &http::HeaderMap) -> PriorityDelta {
    Priority::parse_headers_delta(
        headers
            .get_all(&PRIORITY_HEADER_NAME)
            .iter()
            .filter_map(|v| v.to_str().ok()),
    )
}

/// Writes a response `Priority` header onto `headers` using its compact canonical form.
///
/// Removes any existing `Priority` header if `priority` equals [`Priority::default`].
pub fn set_response_priority(headers: &mut http::HeaderMap, priority: Priority) {
    let s = priority.to_header_value();
    if s.is_empty() {
        headers.remove(&PRIORITY_HEADER_NAME);
    } else if let Ok(val) = HeaderValue::from_str(&s) {
        headers.insert(PRIORITY_HEADER_NAME, val);
    }
}
