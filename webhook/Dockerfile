FROM rust:1.100.1-bookworm@sha256:e8e9a26557403bec5a37ba8b0c3f57ec0992f984ade7dee820071ab418a86b85 AS build
ENV RUSTUP_TOOLCHAIN=1.100.1
WORKDIR /src
COPY Cargo.toml Cargo.lock ./
COPY engine engine
COPY cli cli
COPY policy policy
COPY webhook webhook
RUN cargo build --locked --release -p deletesense-webhook

FROM gcr.io/distroless/cc-debian13:nonroot@sha256:147226966a55b5d45e282d5c504872f2b0abcc2ef2a3a7eba44f8e175f872bdd
LABEL org.opencontainers.image.source="https://github.com/ahmershahdev/deletesense"
COPY --from=build /src/target/release/deletesense-webhook /usr/local/bin/deletesense-webhook
ENV DELETESENSE_LISTEN=0.0.0.0:8443
EXPOSE 8443
USER 65532:65532
ENTRYPOINT ["/usr/local/bin/deletesense-webhook"]
