.PHONY: default configure_debug configure_release build_debug build_release test dev gdb use install uninstall clean

default: build_debug

configure_debug:
	meson setup _build/debug -Dprofile=development --prefix=~/.local

configure_release:
	meson setup _build/release --prefix=~/.local

build_debug: configure_debug
	meson compile -C _build/debug cargo-build

build_release: configure_release
	meson compile -C _build/release cargo-build

test: build_debug
	cd playone && cargo test && cd ../talker && cargo test && cd ../scale && cargo test && cd ../session && cargo test && cd .. && cargo test

dev: build_debug
	RUST_BACKTRACE=FULL _build/debug/target/debug/graffophone

gdb: build_debug
	RUST_BACKTRACE=FULL gdb _build/debug/target/debug/graffophone

lldb: build_debug
	RUST_BACKTRACE=FULL lldb _build/debug/target/debug/graffophone

use: build_release
	_build/release/target/release/graffophone

install: build_release
	meson install -C _build/release

uninstall:
	cargo uninstall

clean:
	cargo clean
	rm -rf _build

# Optionally, remove all files/folders ignored by git as defined
# in .gitignore (-X).
#git clean -dfXq
