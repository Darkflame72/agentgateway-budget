use axum::{
    extract::{Request, State},
    http::HeaderMap,
    middleware::Next,
    response::Response,
};
use opentelemetry::{
    KeyValue, global,
    metrics::{Counter, Histogram},
    propagation::Extractor,
    trace::TracerProvider,
};
use opentelemetry_appender_tracing::layer::OpenTelemetryTracingBridge;
use opentelemetry_otlp::{LogExporter, MetricExporter, Protocol, SpanExporter, WithExportConfig};
use opentelemetry_sdk::{
    Resource, logs::SdkLoggerProvider, metrics::SdkMeterProvider,
    propagation::TraceContextPropagator, trace::SdkTracerProvider,
};
use std::{env, sync::Arc, time::Instant};
use tracing::{Instrument, error, field, info, info_span};
use tracing_opentelemetry::OpenTelemetrySpanExt;
use tracing_subscriber::prelude::*;

#[derive(Clone)]
pub(crate) struct Metrics {
    pub(crate) http_requests: Counter<u64>,
    pub(crate) http_duration: Histogram<f64>,
    pub(crate) authorization_checks: Counter<u64>,
    pub(crate) usage_events: Counter<u64>,
    pub(crate) usage_cost_minor: Counter<u64>,
    pub(crate) usage_cost_distribution: Histogram<u64>,
    pub(crate) input_tokens: Counter<u64>,
    pub(crate) output_tokens: Counter<u64>,
    pub(crate) cached_input_tokens: Counter<u64>,
    pub(crate) cache_write_input_tokens: Counter<u64>,
    pub(crate) budget_requests: Counter<u64>,
    pub(crate) usage_receipt_updates: Counter<u64>,
}

impl Metrics {
    pub(crate) fn new() -> Self {
        let meter = global::meter("agentgateway-budget");
        Self {
            http_requests: meter
                .u64_counter("http.server.requests")
                .with_description("HTTP requests handled")
                .build(),
            http_duration: meter
                .f64_histogram("http.server.duration")
                .with_unit("s")
                .with_description("HTTP request duration")
                .build(),
            authorization_checks: meter
                .u64_counter("budget.authorization.checks")
                .with_description("Gateway budget authorization decisions")
                .build(),
            usage_events: meter
                .u64_counter("budget.usage.events")
                .with_description("New gateway usage events recorded")
                .build(),
            usage_cost_minor: meter
                .u64_counter("budget.usage.cost_minor")
                .with_description("Reported spend in configured currency minor units")
                .build(),
            usage_cost_distribution: meter
                .u64_histogram("budget.usage.cost_minor.distribution")
                .with_unit("currency_minor_unit")
                .with_description("Distribution of individual usage event costs")
                .build(),
            input_tokens: meter.u64_counter("budget.usage.input_tokens").build(),
            output_tokens: meter.u64_counter("budget.usage.output_tokens").build(),
            cached_input_tokens: meter
                .u64_counter("budget.usage.cached_input_tokens")
                .build(),
            cache_write_input_tokens: meter
                .u64_counter("budget.usage.cache_write_input_tokens")
                .build(),
            budget_requests: meter
                .u64_counter("budget.requests")
                .with_description("Budget requests submitted or decided")
                .build(),
            usage_receipt_updates: meter
                .u64_counter("budget.usage.receipt_updates")
                .with_description("Gateway GenAI OTLP receipt state updates")
                .build(),
        }
    }

    pub(crate) fn authorization(&self, result: &'static str, reason: &'static str) {
        self.authorization_checks.add(
            1,
            &[
                KeyValue::new("result", result),
                KeyValue::new("reason", reason),
            ],
        );
    }
}

pub(crate) struct TelemetryGuard {
    pub(crate) tracer: Option<SdkTracerProvider>,
    pub(crate) logger: Option<SdkLoggerProvider>,
    pub(crate) meter: Option<SdkMeterProvider>,
}

impl TelemetryGuard {
    pub(crate) fn shutdown(mut self) {
        if let Some(provider) = self.tracer.take()
            && let Err(e) = provider.shutdown()
        {
            error!(error = %e, "OpenTelemetry trace shutdown failed");
        }
        if let Some(provider) = self.logger.take()
            && let Err(e) = provider.shutdown()
        {
            error!(error = %e, "OpenTelemetry log shutdown failed");
        }
        if let Some(provider) = self.meter.take()
            && let Err(e) = provider.shutdown()
        {
            error!(error = %e, "OpenTelemetry metric shutdown failed");
        }
    }
}

fn telemetry_configured() -> bool {
    env::var("OTEL_EXPORTER_OTLP_ENDPOINT")
        .ok()
        .is_some_and(|v| !v.trim().is_empty())
}

pub(crate) fn init_telemetry() -> Result<TelemetryGuard, Box<dyn std::error::Error + Send + Sync>> {
    global::set_text_map_propagator(TraceContextPropagator::new());
    let filter = tracing_subscriber::EnvFilter::from_default_env();
    if !telemetry_configured() {
        tracing_subscriber::registry()
            .with(filter)
            .with(tracing_subscriber::fmt::layer())
            .init();
        info!(
            "OpenTelemetry export disabled; set OTEL_EXPORTER_OTLP_ENDPOINT to enable OTLP HTTP export"
        );
        return Ok(TelemetryGuard {
            tracer: None,
            logger: None,
            meter: None,
        });
    }

    let resource = Resource::builder()
        .with_service_name(
            env::var("OTEL_SERVICE_NAME").unwrap_or_else(|_| "agentgateway-budget".into()),
        )
        .build();
    let tracer = SdkTracerProvider::builder()
        .with_resource(resource.clone())
        .with_batch_exporter(
            SpanExporter::builder()
                .with_http()
                .with_protocol(Protocol::HttpBinary)
                .build()?,
        )
        .build();
    let logger = SdkLoggerProvider::builder()
        .with_resource(resource.clone())
        .with_batch_exporter(
            LogExporter::builder()
                .with_http()
                .with_protocol(Protocol::HttpBinary)
                .build()?,
        )
        .build();
    let meter = SdkMeterProvider::builder()
        .with_resource(resource)
        .with_periodic_exporter(
            MetricExporter::builder()
                .with_http()
                .with_protocol(Protocol::HttpBinary)
                .build()?,
        )
        .build();
    global::set_tracer_provider(tracer.clone());
    global::set_meter_provider(meter.clone());

    let trace_layer =
        tracing_opentelemetry::layer().with_tracer(tracer.tracer("agentgateway-budget"));
    let log_layer =
        OpenTelemetryTracingBridge::new(&logger).with_filter(tracing_subscriber::EnvFilter::new(
            "info,opentelemetry=off,opentelemetry_otlp=off,hyper=off,reqwest=off,h2=off",
        ));
    tracing_subscriber::registry()
        .with(filter)
        .with(tracing_subscriber::fmt::layer())
        .with(trace_layer)
        .with(log_layer)
        .init();
    info!(
        exporter = "otlp/http-protobuf",
        "OpenTelemetry export enabled"
    );
    Ok(TelemetryGuard {
        tracer: Some(tracer),
        logger: Some(logger),
        meter: Some(meter),
    })
}

struct HeaderExtractor<'a>(&'a HeaderMap);
impl Extractor for HeaderExtractor<'_> {
    fn get(&self, key: &str) -> Option<&str> {
        self.0.get(key).and_then(|value| value.to_str().ok())
    }
    fn keys(&self) -> Vec<&str> {
        self.0.keys().map(|key| key.as_str()).collect()
    }
}

pub(crate) async fn observe_http(
    State(metrics): State<Arc<Metrics>>,
    request: Request,
    next: Next,
) -> Response {
    let parent = global::get_text_map_propagator(|propagator| {
        propagator.extract(&HeaderExtractor(request.headers()))
    });
    let method = request.method().as_str().to_owned();
    let start = Instant::now();
    let span = info_span!("http.server", "http.request.method" = %method, "http.response.status_code" = field::Empty);
    let _ = span.set_parent(parent);
    let response = next.run(request).instrument(span.clone()).await;
    let status = response.status().as_u16();
    let elapsed = start.elapsed().as_secs_f64();
    span.record("http.response.status_code", status as u64);
    let attrs = [
        KeyValue::new("http.request.method", method.clone()),
        KeyValue::new("http.response.status_code", status as i64),
    ];
    metrics.http_requests.add(1, &attrs);
    metrics.http_duration.record(elapsed, &attrs);
    info!(parent: &span, status_code = status, duration_seconds = elapsed, "request completed");
    response
}
