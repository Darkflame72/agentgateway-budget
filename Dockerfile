FROM node:26-bookworm-slim@sha256:91800df00693b328158b9ed5ed77eb28d63afdba500fed37789eed57dc17e214 AS frontend
WORKDIR /ui
COPY crates/agentgateway-budget-ui/frontend/package.json crates/agentgateway-budget-ui/frontend/pnpm-lock.yaml crates/agentgateway-budget-ui/frontend/pnpm-workspace.yaml ./
RUN npm install --global pnpm@12.29.0 && pnpm install --frozen-lockfile
COPY crates/agentgateway-budget-ui/frontend ./
RUN pnpm run build

FROM rust:1.100.1-bookworm@sha256:ee8a3230f0354f37138a93947f3e75893448215e160623e125340aa2da114b1d AS build
WORKDIR /app
COPY Cargo.toml Cargo.lock ./
COPY crates ./crates
COPY --from=frontend /ui/dist ./crates/agentgateway-budget-ui/frontend/dist
RUN cargo build --release --package agentgateway-budget

FROM gcr.io/distroless/cc-debian13:nonroot@sha256:147226966a55b5d45e282d5c504872f2b0abcc2ef2a3a7eba44f8e175f872bdd
WORKDIR /app
COPY --from=build --chown=65532:65532 /app/target/release/agentgateway-budget /usr/local/bin/agentgateway-budget
COPY --from=build --chown=65532:65532 /app/crates/agentgateway-budget-server/migrations ./migrations
ARG BUILD_DATE=""
ARG VERSION="0.1.0"
ARG REVISION=""
ARG SOURCE_URL=""
LABEL org.opencontainers.image.title="Agentgateway Budget Manager" \
      org.opencontainers.image.description="Monthly spend limits, approval workflows, and usage reporting for agentgateway" \
      org.opencontainers.image.version="${VERSION}" \
      org.opencontainers.image.revision="${REVISION}" \
      org.opencontainers.image.created="${BUILD_DATE}" \
      org.opencontainers.image.source="${SOURCE_URL}"
ENV LISTEN_ADDR=0.0.0.0:8080
EXPOSE 8080 8081
USER 65532:65532
ENTRYPOINT ["/usr/local/bin/agentgateway-budget"]
