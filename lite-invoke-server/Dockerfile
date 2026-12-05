# 多阶段构建：rust 编译 → debian-slim 运行
# CI 构建示例：docker buildx build --platform linux/amd64 -t liteinvoke-sync:latest .
FROM rust:1.83-slim AS build
WORKDIR /app
COPY Cargo.toml Cargo.lock ./
COPY src ./src
RUN cargo build --release

FROM debian:bookworm-slim
RUN apt-get update && apt-get install -y ca-certificates && rm -rf /var/lib/apt/lists/*
COPY --from=build /app/target/release/liteinvoke-sync /usr/local/bin/liteinvoke-sync
ENV DATA_DIR=/data
VOLUME /data
EXPOSE 8400
CMD ["liteinvoke-sync"]
