.DEFAULT_GOAL := help

.PHONY: help
help:
	@printf 'Usage: make <target>\n'
	@printf '\n'
	@printf '  help          Show this help\n'
	@printf '  all           Build all targets\n'
	@printf '  test          Run the tests\n'
	@printf '  smoke         Take whole designs through every command, with all films\n'
	@printf '  lint          Run clippy and cargo audit (read-only)\n'
	@printf '  types         Check the types in the scripts for Blender\n'
	@printf '  deny          Check licenses, sources, and advisories\n'
	@printf '  format        Apply cargo fmt in place\n'
	@printf '  format-check  Check formatting without changing files\n'
	@printf '  check         format-check, lint, types, deny, test, pre-commit\n'
	@printf '  examples      Write the outputs of the examples again\n'
	@printf '  clean         Remove build artifacts and generated output\n'

.PHONY: all
all:
	cargo build --all-targets --all-features

.PHONY: test
test:
	cargo test --all-features

.PHONY: smoke
smoke:
	cargo test -p seamwright --test smoke --test trials -- --include-ignored

.PHONY: lint
lint:
	cargo clippy --all-targets --all-features -- -D warnings
	cargo audit

.PHONY: types
types:
	cd crates/cli/blender && ty check

.PHONY: deny
deny:
	cargo deny check

.PHONY: format
format:
	cargo fmt

.PHONY: format-check
format-check:
	cargo fmt --check

.PHONY: check
check: format-check lint types deny test
	pre-commit run --all-files

# The pictures of the finished work come from `seamwright film`, and are not written here.
.PHONY: examples
examples:
	cargo build --release
	set -e; for file in examples/*.star; do \
		out=examples/output/$$(basename $$file .star); \
		mkdir -p $$out; \
		target/release/seamwright check $$file > $$out/report.txt; \
		target/release/seamwright render $$file -o $$out/pattern.png > /dev/null; \
		target/release/seamwright export $$file -o $$out > /dev/null; \
	done

.PHONY: clean
clean:
	cargo clean
	rm -rf out
