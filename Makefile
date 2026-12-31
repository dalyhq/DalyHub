.DEFAULT_GOAL := help
SHELL := /bin/bash
COMPOSE_LOCAL := docker compose -f infra/docker-compose.local.yml
DEV_DB := postgres://dalyhub:dalyhub@127.0.0.1:5300/dalyhub

.PHONY: help up down server web demo check lint test test-docker web-check languages image design brand icons shots preview check-design

help: ## показать команды
	@grep -E '^[a-zA-Z_-]+:.*?## ' $(MAKEFILE_LIST) | awk 'BEGIN {FS = ":.*?## "}; {printf "  \033[36m%-13s\033[0m %s\n", $$1, $$2}'

# ─── Разработка ───
.env: ## создать .env для разработки со случайным ключом
	@umask 077; { \
	  echo "DALYHUB_DATABASE_URL=$(DEV_DB)"; \
	  echo "DALYHUB_PUBLIC_URL=http://localhost:3300"; \
	  echo "DALYHUB_LISTEN=127.0.0.1:8300"; \
	  echo "DALYHUB_SECRET_KEY=$$(openssl rand -hex 32)"; \
	  echo "DALYHUB_DATA_DIR=data"; \
	  echo "DALYHUB_CHECK_UPDATES=false"; } > .env; mkdir -p data
	@echo "Создан .env"

up: ## поднять Postgres на :5300
	$(COMPOSE_LOCAL) up -d --wait

down: ## остановить Postgres
	$(COMPOSE_LOCAL) down

server: .env ## сервер на :8300
	set -a; . ./.env; set +a; cargo run -p dalyhub-server

web: ## сайт на :3300, /api и /oauth идут на :8300
	cd apps/web && bun install && bun run dev

demo: ## пробный дом: поддельные кино и музыка с вымышленными людьми (нужны make server и сеть)
	bun tools/demo.mjs

# ─── Проверки ───
check: lint test web-check languages ## всё сразу

lint: ## формат и линтер
	cargo fmt --all --check
	cargo clippy --workspace --all-targets --all-features -- -D warnings

test: ## тесты; нужен make up: каждый тест создаёт свою базу
	DATABASE_URL=$(DEV_DB) cargo test --workspace

test-docker: ## поставить, обновить и откатить сервис на настоящем Docker, около минуты
	cargo test -p dalyhub-docker -- --include-ignored

web-check: ## линтер, типы и тесты сайта
	cd apps/web && bun run lint && bun run typecheck && bun test

languages: ## словари: одинаковый набор фраз на ru, uk и en, без пропавших и лишних
	cd apps/web && bun run i18n-check

image: ## образ docker с сервером и сайтом
	docker build -f infra/Dockerfile -t dalyhub:local .

# ─── Макеты ───
design: ## витрина макетов: http://localhost:4300
	bun design/tools/serve.mjs

brand: ## пересобрать знак и иконки
	bun design/tools/brand.mjs

icons: ## пересобрать набор значков макетов
	bun design/tools/icons.mjs

shots: ## снимки макетов: make shots d=a
	design/tools/shots.sh $(d)

preview: ## картинки витрины из готовых снимков
	python3 design/tools/preview.py

check-design: ## сценарии, ширина и цели касания во всех направлениях (нужен запущенный make design)
	bun design/tools/check.mjs
