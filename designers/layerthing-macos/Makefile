APP_NAME := LayerThing
APP_PROJECT := LayerThing.xcodeproj
APP_WORKSPACE := LayerThing.xcworkspace
APP_SCHEME ?= LayerThing
APP_PLATFORM := macos
APP_GENERATOR := xcodegen
CONFIGURATION ?= Debug
# STRICT=1 turns warnings into errors and enables complete concurrency checking.
# Off by default so `make build` matches what Xcode does; use STRICT=1 for a hardening pass.
STRICT ?= 0
ifeq ($(STRICT),1)
STRICT_FLAGS := GCC_TREAT_WARNINGS_AS_ERRORS=YES SWIFT_TREAT_WARNINGS_AS_ERRORS=YES SWIFT_STRICT_CONCURRENCY=complete
else
STRICT_FLAGS :=
endif
# Per-project overrides that survive a toolkit upgrade, e.g.
#   CODESIGN_FLAGS := CODE_SIGNING_ALLOWED=NO CODE_SIGNING_REQUIRED=NO
CODESIGN_FLAGS ?=
-include Makefile.local
SIM_NAME ?= 
TARGET_PREFIX := 
SCRIPTS_DIR := ./scripts

WORKSPACE ?= $(firstword $(wildcard *.xcworkspace))
PROJECT ?= $(firstword $(wildcard *.xcodeproj))
ifeq ($(strip $(PROJECT)),)
PROJECT := $(APP_PROJECT)
endif

ifeq ($(strip $(WORKSPACE)),)
BUILD_FILE_FLAG := -project $(PROJECT)
else
BUILD_FILE_FLAG := -workspace $(WORKSPACE)
endif

ifeq ($(TARGET_PREFIX),)
.DEFAULT_GOAL := build-and-run
endif

XCBUILD := $(SCRIPTS_DIR)/xcbuild.sh

ifeq ($(origin AGENT_NAME), undefined)
AGENT_NAME := $(shell $(SCRIPTS_DIR)/resolve_agent_name.sh)
endif

# CODEX is the designer's own build. Every other AGENT_NAME gets its own bundle id and claims no documents,
# so Finder, `open -b` and the CLI never pick an agent build in place of the designer's app.
ifeq ($(AGENT_NAME),CODEX)
IDENTITY_FLAGS :=
else
IDENTITY_FLAGS := LT_BUNDLE_ID_SUFFIX=.agent LT_HANDLER_RANK=None
endif
# The build number is the git commit count.
BUILD_NUMBER := $(shell git rev-list --count HEAD 2>/dev/null || echo 1)
APP_FLAGS := $(IDENTITY_FLAGS) CURRENT_PROJECT_VERSION=$(BUILD_NUMBER)

DERIVED_BASE := build/DerivedData
DERIVED := $(DERIVED_BASE)/$(AGENT_NAME)
LOG_DIR := build/logs/$(AGENT_NAME)
CACHE_ROOT := $(CURDIR)/build/cache/$(AGENT_NAME)
TMPDIR_PATH := $(CURDIR)/build/tmp/$(AGENT_NAME)

ifeq ($(APP_PLATFORM),ios)
PLATFORM_SUFFIX := -iphonesimulator
else
PLATFORM_SUFFIX :=
DESTINATION := platform=macOS,arch=arm64
endif

BUILD_PRODUCTS := $(DERIVED)/Build/Products/$(CONFIGURATION)$(PLATFORM_SUFFIX)
APP_PATH := $(BUILD_PRODUCTS)/$(APP_SCHEME).app

PHONY_TARGETS := $(TARGET_PREFIX)help $(TARGET_PREFIX)diagnose $(TARGET_PREFIX)build \
	$(TARGET_PREFIX)test $(TARGET_PREFIX)run $(TARGET_PREFIX)build-and-run \
	$(TARGET_PREFIX)build-and-run-background $(TARGET_PREFIX)clean $(TARGET_PREFIX)agent-verify \
	project cli engine-test
.PHONY: $(PHONY_TARGETS)

$(TARGET_PREFIX)help:
	@printf "%s\n" \
		"Targets:" \
		"  make $(TARGET_PREFIX)build                    Build the app and the layerthing CLI (STRICT=1 for warnings-as-errors)" \
		"  make $(TARGET_PREFIX)diagnose                 Print toolchain + config info" \
		"  make $(TARGET_PREFIX)test                     Run the app tests and the engine suite" \
		"  make $(TARGET_PREFIX)run                      Run app (assumes prior build)" \
		"  make $(TARGET_PREFIX)build-and-run            Build then run" \
		"  make $(TARGET_PREFIX)build-and-run-background Build then run in background" \
		"  make $(TARGET_PREFIX)clean                    Clean derived data + logs" \
		"  make $(TARGET_PREFIX)agent-verify             Build, test, and check Currents against Dotwork (when present)" \
		"  make cli                      Build only the release layerthing CLI (.mcp.json runs it)" \
		"  make engine-test              Run only the engine suite"

$(TARGET_PREFIX)diagnose:
ifeq ($(APP_PLATFORM),ios)
	@APP_PROJECT="$(PROJECT)" \
		APP_WORKSPACE="$(WORKSPACE)" \
		APP_BUILD_FILE="$$( [ -n "$(WORKSPACE)" ] && printf "%s" "$(WORKSPACE)" || printf "%s" "$(PROJECT)" )" \
		APP_SCHEME="$(APP_SCHEME)" \
		APP_PLATFORM="$(APP_PLATFORM)" \
		APP_GENERATOR="$(APP_GENERATOR)" \
		APP_DESTINATION="$$( $(SCRIPTS_DIR)/resolve_sim_destination.sh --sim-name "$(SIM_NAME)" 2>/dev/null || true)" \
		AGENT_NAME="$(AGENT_NAME)" \
		CACHE_ROOT="$(CACHE_ROOT)" \
		TMPDIR="$(TMPDIR_PATH)" \
		$(SCRIPTS_DIR)/diagnose.sh
else
	@APP_PROJECT="$(PROJECT)" \
		APP_WORKSPACE="$(WORKSPACE)" \
		APP_BUILD_FILE="$$( [ -n "$(WORKSPACE)" ] && printf "%s" "$(WORKSPACE)" || printf "%s" "$(PROJECT)" )" \
		APP_SCHEME="$(APP_SCHEME)" \
		APP_PLATFORM="$(APP_PLATFORM)" \
		APP_GENERATOR="$(APP_GENERATOR)" \
		APP_DESTINATION="$(DESTINATION)" \
		AGENT_NAME="$(AGENT_NAME)" \
		CACHE_ROOT="$(CACHE_ROOT)" \
		TMPDIR="$(TMPDIR_PATH)" \
		$(SCRIPTS_DIR)/diagnose.sh
endif

$(TARGET_PREFIX)build: project cli
ifeq ($(APP_PLATFORM),ios)
	@DESTINATION="$$( $(SCRIPTS_DIR)/resolve_sim_destination.sh --sim-name "$(SIM_NAME)")"; \
	if [ -z "$$DESTINATION" ]; then echo "No iOS Simulator found."; exit 1; fi; \
	LOG_DIR="$(LOG_DIR)" CACHE_ROOT="$(CACHE_ROOT)" TMPDIR="$(TMPDIR_PATH)" $(XCBUILD) --label "$(AGENT_NAME)" --action build -- \
		$(BUILD_FILE_FLAG) \
		-scheme $(APP_SCHEME) \
		-configuration $(CONFIGURATION) \
		-destination "$$DESTINATION" \
		-derivedDataPath $(DERIVED) \
		$(STRICT_FLAGS) $(CODESIGN_FLAGS) $(APP_FLAGS) \
		build
else
	@LOG_DIR="$(LOG_DIR)" CACHE_ROOT="$(CACHE_ROOT)" TMPDIR="$(TMPDIR_PATH)" $(XCBUILD) --label "$(AGENT_NAME)" --action build -- \
		$(BUILD_FILE_FLAG) \
		-scheme $(APP_SCHEME) \
		-configuration $(CONFIGURATION) \
		-destination '$(DESTINATION)' \
		-derivedDataPath $(DERIVED) \
		$(STRICT_FLAGS) $(CODESIGN_FLAGS) $(APP_FLAGS) \
		build
endif

$(TARGET_PREFIX)test: project
ifeq ($(APP_PLATFORM),ios)
	@DESTINATION="$$( $(SCRIPTS_DIR)/resolve_sim_destination.sh --sim-name "$(SIM_NAME)")"; \
	if [ -z "$$DESTINATION" ]; then echo "No iOS Simulator found."; exit 1; fi; \
	LOG_DIR="$(LOG_DIR)" CACHE_ROOT="$(CACHE_ROOT)" TMPDIR="$(TMPDIR_PATH)" $(XCBUILD) --label "$(AGENT_NAME)" --action test -- \
		$(BUILD_FILE_FLAG) \
		-scheme $(APP_SCHEME) \
		-configuration $(CONFIGURATION) \
		-destination "$$DESTINATION" \
		-derivedDataPath $(DERIVED) \
		$(STRICT_FLAGS) $(CODESIGN_FLAGS) $(APP_FLAGS) \
		test
else
	@LOG_DIR="$(LOG_DIR)" CACHE_ROOT="$(CACHE_ROOT)" TMPDIR="$(TMPDIR_PATH)" $(XCBUILD) --label "$(AGENT_NAME)" --action test -- \
		$(BUILD_FILE_FLAG) \
		-scheme $(APP_SCHEME) \
		-configuration $(CONFIGURATION) \
		-destination '$(DESTINATION)' \
		-derivedDataPath $(DERIVED) \
		$(STRICT_FLAGS) $(CODESIGN_FLAGS) $(APP_FLAGS) \
		test
endif
	@$(MAKE) --no-print-directory engine-test

# The engine package's own suite (formats, dials, state machine, socket, MCP).
engine-test:
	@set -o pipefail; cd Engine && swift test --quiet 2>&1 | tail -15

$(TARGET_PREFIX)run:
ifeq ($(APP_PLATFORM),ios)
	@$(SCRIPTS_DIR)/run_app_ios_sim.sh --app-path "$(APP_PATH)" --sim-name "$(SIM_NAME)"
else
	@$(SCRIPTS_DIR)/run_app_macos.sh --app-path "$(APP_PATH)" --replace-app-path
endif

$(TARGET_PREFIX)build-and-run: $(TARGET_PREFIX)build $(TARGET_PREFIX)run

$(TARGET_PREFIX)build-and-run-background: $(TARGET_PREFIX)build
ifeq ($(APP_PLATFORM),ios)
	@$(SCRIPTS_DIR)/run_app_ios_sim.sh --app-path "$(APP_PATH)" --sim-name "$(SIM_NAME)" --background
else
	@$(SCRIPTS_DIR)/run_app_macos.sh --app-path "$(APP_PATH)" --background
endif

$(TARGET_PREFIX)clean:
	@$(SCRIPTS_DIR)/clean.sh

# Dotwork's pinned Currents sources, present only when this tree sits inside the Dotwork repo.
DOTWORK_ASSETS := ../../packages/render-host/assets

$(TARGET_PREFIX)agent-verify:
	@$(MAKE) --no-print-directory $(TARGET_PREFIX)build
	@$(MAKE) --no-print-directory $(TARGET_PREFIX)test
	@if [ -d "$(DOTWORK_ASSETS)/compiled/currents-wgsl" ] && [ -f "$(DOTWORK_ASSETS)/modules/currents-wgsl/module.json" ]; then \
		python3 $(SCRIPTS_DIR)/sync_currents_shader.py --check; \
	else \
		echo "skipping Currents contract check: no Dotwork packages at $(DOTWORK_ASSETS)"; \
	fi

# The Xcode project is generated from project.yml and not kept in git.
project:
	@xcodegen generate --quiet

# The layerthing command-line tool (call, commands, mcp), as .mcp.json expects it.
cli:
	@cd Engine && swift build -c release --product layerthing
