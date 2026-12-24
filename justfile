set dotenv-load := true
pnpm := "npx --yes pnpm@12.29.0"

default: check

fmt:
    cargo fmt --all

fmt-check:
    cargo fmt --all -- --check

ui-install:
    cd crates/agentgateway-budget-ui/frontend && {{pnpm}} install --frozen-lockfile

ui-build:
    cd crates/agentgateway-budget-ui/frontend && {{pnpm}} run build

ui-test:
    cd crates/agentgateway-budget-ui/frontend && {{pnpm}} test

ui-lint:
    cd crates/agentgateway-budget-ui/frontend && {{pnpm}} run lint

ui-format:
    cd crates/agentgateway-budget-ui/frontend && {{pnpm}} run format

ui-format-check:
    cd crates/agentgateway-budget-ui/frontend && {{pnpm}} run format:check

ui-dev:
    cd crates/agentgateway-budget-ui/frontend && npm run dev

harness-up:
    docker compose -p agentgateway-budget-harness -f compose.harness.yaml up --build -d mock-oidc budget-app mock-llm agentgateway

harness-down:
    docker compose -p agentgateway-budget-harness -f compose.harness.yaml down

harness-test:
    cargo test --workspace --all-targets

check: ui-install ui-build ui-test ui-lint ui-format-check fmt-check lint docs-build
    cargo check --workspace --all-targets

lint:
    cargo clippy --workspace --all-targets -- -D warnings

docs:
    uv run --group docs zensical serve

docs-build:
    uv run --group docs zensical build

docs-lock:
    uv lock

nix-lock:
    nix flake lock

hooks:
    prek run --all-files

setup-hooks:
    prek init
