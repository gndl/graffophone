.PHONY: default build install uninstall test clean

default: build

build:
	meson compile -C builddir cargo-build

test:
	cargo test

exec:
	graffophone

run: exec

gdb: build
	gdb builddir/target/debug/graffophone

install:
	meson install -C builddir

uninstall:
	cargo uninstall

clean:
	cargo clean
# Optionally, remove all files/folders ignored by git as defined
# in .gitignore (-X).
#git clean -dfXq
