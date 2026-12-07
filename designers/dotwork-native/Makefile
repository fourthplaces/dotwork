# open -a needs a full path.
APP := $(CURDIR)/target/Dotwork Native.app
SAMPLE := assets/currents.bundle.json

.PHONY: build test run sample

# A release build, wrapped in an app bundle (scripts/bundle.sh says why it needs one).
build:
	cargo build --release
	scripts/bundle.sh release

test:
	cargo test

# Build, then open the app.
run: build
	open "$(APP)"

# Build, then open the app with the sample look on a new canvas.
sample: build
	open -a "$(APP)" $(SAMPLE)
