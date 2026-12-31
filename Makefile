# The commands of this project; "make" alone lists them. Each only starts cargo or a script, which says more of itself.
# There is no "clean": target/ also has the drives of the virtual machines, the RetroArch that was built, and images.

# A crate for "make test", and what "make run" gives to Credenza.
P ?=
ARGS ?=

# In the container there are all libraries, also those for a computer without a desktop.
in_container := scripts/vm/build.sh
# Here the compositor is built for desktops alone, which takes no more libraries than Credenza.
for_desktops := -p hub-compositor --no-default-features

.DEFAULT_GOAL := help
.NOTPARALLEL:
.PHONY: help build run retroarch fmt lint test check flatpak rpm image dist vm vm-stop vm-test

help: ## List these commands
	@awk -F ':.*## ' '/^[a-z-]+:.*## / { printf "make %-10s %s\n", $$1, $$2 }' $(firstword $(MAKEFILE_LIST))

build: ## Build Credenza and its five programs
	cargo build --workspace --exclude hub-compositor
	cargo build $(for_desktops)

run: build ## Build and open Credenza in a window; ARGS="..." adds options
	$${CARGO_TARGET_DIR:-target}/debug/hub-desktop --windowed $(ARGS)

retroarch: ## Build RetroArch with its cores and shaders; downloads about 300 MB the first time
	vendor/retroarch/build.sh

fmt: ## Format the code
	cargo fmt --all

lint: ## Check the format and the wiki, and run clippy in a container
	cargo fmt --all --check
	scripts/check-wiki.py
	$(in_container) clippy --locked --workspace --all-targets --all-features -- -D warnings

test: ## Run all tests, or those of one crate: P=hub-core
ifeq ($(P),)
	cargo test --locked --workspace --exclude hub-compositor --no-fail-fast --features hub-input/pad-test
	cargo test --locked $(for_desktops)
else ifeq ($(P),hub-compositor)
	cargo test --locked $(for_desktops)
else
	cargo test --locked -p $(P)
endif

check: lint test ## All that has to pass before a commit: lint and test

flatpak: ## Make the Flatpak, for a computer with a desktop
	packaging/flatpak/build.sh

rpm: ## Make the packages that the image is made of and updated from
	packaging/rpm/build.sh

image: ## Make the image of a whole machine, for a computer without a desktop; makes the packages first
	packaging/image/build.sh

dist: flatpak image ## Make all that is released: flatpak and image

vm: ## Make the image and open it in a new virtual machine, in place of the last one
	packaging/image/build.sh --quick
	scripts/vm/image.sh new
	VM_DISPLAY=$${VM_DISPLAY:-gtk} scripts/vm/image.sh start

vm-stop: ## Turn the virtual machines off
	scripts/vm/image.sh stop
	scripts/vm/vm.sh stop

vm-test: ## Run all tests in a virtual machine with Fedora, which is made the first time
	scripts/vm/vm.sh ready
	scripts/vm/test.sh
