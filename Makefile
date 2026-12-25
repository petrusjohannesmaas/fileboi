# Commands for fileboi. OUT is where `make snapshots` writes the snapshots, for a run in a copy
# of the repository.
OUT ?= .
TARGET := x86_64-unknown-linux-musl
BUNDLE := $(HOME)/bundles/fileboi/fileboi

.PHONY: test lint deny snapshots bundle

test:
	cargo test --locked

lint:
	cargo fmt --check
	cargo clippy --all-targets --locked -- -D warnings

deny:
	cargo deny check

# After a change to the screen: write the snapshots, then review them with git diff.
snapshots:
	INSTA_UPDATE=always cargo test --locked --test render
	if [ "$(OUT)" != "." ]; then rm -rf $(OUT)/tests/snapshots && cp -r tests/snapshots $(OUT)/tests/snapshots; fi

# A static release binary in ~/bundles/fileboi/. Installs nothing.
bundle:
	cargo build --release --locked --target $(TARGET)
	mkdir -p $(dir $(BUNDLE))
	cp target/$(TARGET)/release/fileboi $(BUNDLE).new
	mv $(BUNDLE).new $(BUNDLE)
	@echo "Bundled $(BUNDLE)"

# Targets for one machine, when the file exists.
-include local.mk
