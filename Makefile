.PHONY: default build install uninstall test clean

default: build

configure:
	meson setup builddir -Dprofile=development --prefix=~/.local

build: configure
	meson compile -C builddir cargo-build

test: build
	cargo test

exec: build
	RUST_BACKTRACE=FULL builddir/target/debug/graffophone

run: exec

gdb: build
	gdb builddir/target/debug/graffophone

install: build
	meson install -C builddir

uninstall:
	cargo uninstall

clean:
	cargo clean
	rm -rf builddir
	
# Optionally, remove all files/folders ignored by git as defined
# in .gitignore (-X).
#git clean -dfXq
