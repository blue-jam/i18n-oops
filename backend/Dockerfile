FROM rust:1.96.0-trixie AS build
RUN apt-get update && apt-get install -y --no-install-recommends cmake && rm -rf /var/lib/apt/lists/*
WORKDIR /src
COPY . .
# Release builds ignore the LOCAL_TEST_* credentials.
RUN cargo build --release --locked

FROM debian:trixie-slim
# curl serves the health check.
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates curl libssl3t64 \
    && rm -rf /var/lib/apt/lists/*
COPY --from=build /src/target/release/i18n-oops-api /usr/local/bin/
USER nobody
ENV BIND_ADDR=0.0.0.0:4000
EXPOSE 4000
CMD ["i18n-oops-api"]
