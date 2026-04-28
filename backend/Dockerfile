FROM rust:1.88-slim AS builder

WORKDIR /app

RUN apt-get update && apt-get install -y pkg-config libssl-dev && rm -rf /var/lib/apt/lists/*

COPY Cargo.toml Cargo.lock ./
RUN mkdir src && echo "fn main() {}" > src/main.rs && cargo build --release && rm -rf src

COPY src ./src
COPY prompts ./prompts
RUN touch src/main.rs && cargo build --release


FROM debian:bookworm-slim

RUN apt-get update && apt-get install -y ca-certificates git openssh-client libssl3 ripgrep && rm -rf /var/lib/apt/lists/*

WORKDIR /app

COPY --from=builder /app/target/release/mimir-backend ./
COPY --from=builder /app/prompts ./prompts
COPY config ./config

RUN mkdir -p data/code-cache data/.ssh

VOLUME ["/app/data"]

EXPOSE 8000

CMD ["./mimir-backend"]
