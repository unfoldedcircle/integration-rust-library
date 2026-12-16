#!/bin/sh
# Builds the driver for the Remote and packs the archive that installs it, in target/dist.
#
# Needs cross (https://github.com/cross-rs/cross) and Docker: the Remote runs a statically
# linked aarch64 binary, which cross builds for the target aarch64-unknown-linux-musl.
set -eu

TARGET=aarch64-unknown-linux-musl
BINARY={{project-name}}

cd "$(dirname "$0")"
VERSION=$(sed -n 's/^version = "\(.*\)"$/\1/p' Cargo.toml | head -n 1)
DRIVER_ID=$(sed -n 's/.*"driver_id": *"\([^"]*\)".*/\1/p' driver.json)
# The Remote installs an archive only with a version of up to 20 characters.
if [ "${#VERSION}" -gt 20 ]; then
    echo "The version $VERSION is longer than 20 characters: the Remote refuses the archive." >&2
    exit 1
fi

# The intro page of the setup: without it the Remote sets the driver up without a setup.
if ! grep -q '"setup_data_schema"' driver.json; then
    echo "Warning: driver.json has no setup_data_schema: the driver has no setup." >&2
fi

cross build --release --target "$TARGET"

DIST=target/dist/$DRIVER_ID
rm -rf "$DIST"
mkdir -p "$DIST/bin"
cp "target/$TARGET/release/$BINARY" "$DIST/bin/driver"
# The Remote shows the version of driver.json; the binary takes it from Cargo.toml.
sed "s/\"version\": *\"[^\"]*\"/\"version\": \"$VERSION\"/" driver.json > "$DIST/driver.json"
# A custom icon: "icon": "custom:<file>" in driver.json, with the file next to it.
ICON=$(sed -n 's/.*"icon": *"custom:\([^"]*\)".*/\1/p' driver.json)
if [ -n "$ICON" ]; then
    cp "$ICON" "$DIST/"
fi

ARCHIVE=target/dist/$DRIVER_ID-$VERSION-aarch64.tar.gz
tar -czf "$ARCHIVE" -C "$DIST" .
echo "$ARCHIVE"
