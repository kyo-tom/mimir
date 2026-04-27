.PHONY: build build-frontend build-backend dev clean

# 全量构建：先构建前端，再构建后端
build: build-frontend build-backend

build-frontend:
	cd frontend && npm install && npm run build

build-backend:
	cargo build --release --manifest-path backend/Cargo.toml

# 启动后端（生产模式，使用 frontend-dist 静态文件）
run:
	./backend/target/release/mimir-backend

# 开发模式：同时启动后端（dev build）和前端 dev server
dev:
	cargo build --manifest-path backend/Cargo.toml
	@echo "Starting backend and frontend dev servers..."
	@trap 'kill 0' INT; \
	  ./backend/target/debug/mimir-backend & \
	  cd frontend && npm run dev & \
	  wait

clean:
	cargo clean --manifest-path backend/Cargo.toml
	rm -rf frontend-dist
