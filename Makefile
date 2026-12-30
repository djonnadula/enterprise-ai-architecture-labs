CARGO ?= cargo

.PHONY: run test verify export lint up down retry-check

run:
	$(CARGO) run --locked -- serve --host 127.0.0.1 --port 8787

test:
	$(CARGO) test --locked
	$(CARGO) run --locked -- experiment --check

export:
	mkdir -p out
	$(CARGO) run --locked -- export out/Dashboard.html
	test -s out/Dashboard.html

verify: test export retry-check

retry-check:
	cd labs/02-retry-amplification && sh scripts/verify.sh

lint:
	$(CARGO) fmt --all -- --check
	$(CARGO) clippy --locked --all-targets -- -D warnings

up:
	docker compose up --build --wait --wait-timeout 60

down:
	docker compose down
