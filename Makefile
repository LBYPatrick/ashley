.PHONY: help generate clean list install uninstall format tidy update upgrade test

SHELL := /bin/bash
VERSION := $(shell cat VERSION 2>/dev/null | tr -d '\n' || echo "0.1.0")

help: ## Show this help message
	@echo "Available targets:"
	@grep -E '^[a-zA-Z_-]+:.*?## .*$$' $(MAKEFILE_LIST) | awk 'BEGIN {FS = ":.*?## "}; {printf "  \033[36m%-15s\033[0m %s\n", $$1, $$2}'

INSTALL_DIR ?= $(HOME)/.local/bin

install: build ## Build and install the native CLI and skills (AGENT=all|both|key, SKILLS_ONLY=1 skips agent installation)
	@ASHLEY_BOOTSTRAP=1 bash scripts/install.sh --binary build/ash --version "$(VERSION)" --install-dir "$(INSTALL_DIR)"
	@ASHLEY_INSTALL_DIR="$(INSTALL_DIR)" "$(INSTALL_DIR)/ash" install $(if $(AGENT),--agent $(AGENT),) $(if $(SKILLS_ONLY),--skills-only,)

uninstall: build ## Remove Ashley skill links and the installed binary; retain user data
	@./build/ash uninstall
	@rm -f "$(INSTALL_DIR)/ash"

generate: build ## Generate skills with the native CLI
	@./build/ash --root "$(CURDIR)" generate --output "$(CURDIR)"

list: build ## List available skill definitions
	@./build/ash --root "$(CURDIR)" list

format: ## Format Rust source and validate shell syntax
	@bash tidy.sh
tidy: format

clean: ## Remove build outputs, release archives, generated skills and test caches
	@rm -rf target/ build/ dist/ generated/ test-results/
	@rm -f coverage.out build-coverage.out
	@echo "Build outputs and caches removed."

update: build ## Update an explicit developer checkout (BRANCH=main, SKIP_TOOL=1 skips agent updates)
	@./build/ash --root "$(CURDIR)" update --branch $(or $(BRANCH),main)

upgrade: build ## Upgrade coding-agent CLIs (AGENT=key, default: all)
	@./build/ash upgrade $(if $(AGENT),$(AGENT),--all)

.PHONY: test-integration build gate format-check lint package dist publish release-check workflow-check

test: ## Run Rust unit tests and executable integration tests
	cargo test --locked --all-targets
	@$(MAKE) --no-print-directory test-integration

PLATFORM ?= $(GOOS)
ARCH ?= $(GOARCH)
BUILD_OUTPUT ?= build/ash$(if $(filter windows,$(PLATFORM)),.exe,)

build: ## Build the Rust executable (PLATFORM, ARCH, and BUILD_OUTPUT are optional)
	@bash scripts/dev/build-rust.sh "$(PLATFORM)" "$(ARCH)" "$(BUILD_OUTPUT)"

test-integration: build ## Test the executable, terminal UI, package, installer, and migration
	python3 -B -m unittest discover -s tests/integration -p 'test_*.py' -v

format-check: ## Check Rust formatting and shell syntax
	cargo fmt --check
	@bash -n tidy.sh
	@while IFS= read -r -d '' script; do bash -n "$$script" || exit; done < <(find scripts -type f -name '*.sh' -print0)

workflow-check: ## Validate GitHub Actions syntax and expressions
	bash scripts/dev/check-workflows.sh

lint: format-check workflow-check
	cargo clippy --locked --all-targets

gate: ## Full local/CI gate: formatting, tests, build and installation
	@$(MAKE) --no-print-directory lint
	@$(MAKE) --no-print-directory test

package: ## Build a binary release archive (PLATFORM=darwin|linux ARCH=arm64|amd64)
	@bash scripts/release/package.sh $(PLATFORM) $(ARCH)

dist: ## Build all four binary release archives and checksums
	@for platform in darwin linux; do \
		for arch in arm64 amd64; do \
			bash scripts/release/package.sh "$$platform" "$$arch" || exit; \
		done; \
	done

release-check: ## Verify release identity and full parity for stable releases (TAG=vX.Y.Z)
	cargo run --quiet --locked --bin ash-release -- check "$(TAG)"

publish: ## Gate, update versions, push/tag and draft a binary release (V=... NOTES=notes.md YES=1)
	@V="$(V)" NOTES="$(NOTES)" YES="$(YES)" bash scripts/release/publish.sh
