# Shared C ABI build paths; sourced with ROOT set.
CRATE_DIR="$ROOT/bindings/c"

case "$(uname -s)" in
  Darwin) LIB_NAME="libstegoeggo_c.dylib" ;;
  *) LIB_NAME="libstegoeggo_c.so" ;;
esac

CARGO_TARGET=""
case "$(cc -dumpmachine 2>/dev/null || echo native)" in
  x86_64-apple-darwin*) CARGO_TARGET="x86_64-apple-darwin" ;;
esac

if [ -n "$CARGO_TARGET" ]; then
  LIB="$CRATE_DIR/target/$CARGO_TARGET/release/$LIB_NAME"
else
  LIB="$CRATE_DIR/target/release/$LIB_NAME"
fi

build_cdylib() {
  if [ -n "$CARGO_TARGET" ]; then
    cargo build --manifest-path "$CRATE_DIR/Cargo.toml" --locked --release --target "$CARGO_TARGET"
  else
    cargo build --manifest-path "$CRATE_DIR/Cargo.toml" --locked --release
  fi
}
