.PHONY: build test bootstrap demo acceptance verify neg-controls serve gui diagrams lint research clean

RUN_ID ?= first-demo
EVIDENCE ?= evidence/$(RUN_ID)
PORT ?= 8790

build:
	cargo build --workspace --release

test:
	cargo test --workspace

bootstrap:
	cargo run --release -p df-cli -- bootstrap --out-dir data/seattle-pack

demo:
	cargo run --release -p df-cli -- demo --run-id $(RUN_ID) --out-dir $(EVIDENCE)

acceptance:
	cargo run --release -p df-cli -- acceptance --out-dir evidence/acceptance

verify:
	cargo run --release -p df-cli -- verify --bundle $(EVIDENCE) --out $(EVIDENCE)/verification_report.json

neg-controls:
	cargo run --release -p df-cli -- neg-controls --bundle evidence/acceptance --out evidence/acceptance/negative_controls.json

gui: serve

serve:
	cargo run --release -p df-cli -- serve --pack data/seattle-pack/region_pack.json --port $(PORT)

diagrams:
	python3 scripts/render_diagrams.py

lint:
	python3 scripts/lint_docs.py
	cargo clippy --workspace --all-targets -- -D warnings

research:
	python3 research/run_experiments.py

clean:
	cargo clean
	rm -rf evidence dist_pkg upload_assets release_assets
