FROM rust:1.100.1-slim-bookworm AS builder
WORKDIR /build
COPY Cargo.toml Cargo.lock ./
COPY src/ src/
COPY data/ data/
COPY web/ web/
RUN cargo build --locked --release --bin dispatch-desk

FROM debian:bookworm-slim
COPY --from=builder /build/target/release/dispatch-desk /usr/local/bin/dispatch-desk
USER 65532:65532
EXPOSE 8787
HEALTHCHECK --interval=5s --timeout=3s --start-period=5s --retries=5 \
  CMD ["/usr/local/bin/dispatch-desk", "health"]
ENTRYPOINT ["/usr/local/bin/dispatch-desk"]
CMD ["serve", "--host", "0.0.0.0", "--port", "8787"]
