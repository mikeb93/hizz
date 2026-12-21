#!/bin/sh
# Runs the test build of the app with a synthetic file and checks the exported image.
# First: npm run testdata && npm run build:e2e
set -eu
cd "$(dirname "$0")/.."

image="$PWD/target/end-to-end.png"
rm -f "$image"
SELF_TEST_IMAGE="$image" ./target/debug/hizz "$PWD/testdata/generated/format-44100-16-stereo.flac"
node -e '
  const png = require("node:fs").readFileSync(process.argv[1]);
  const size = [png.readUInt32BE(16), png.readUInt32BE(20)].join(" x ");
  if (png.toString("latin1", 1, 4) !== "PNG" || size !== "1920 x 1080") {
    throw new Error("unexpected image: " + size);
  }
  console.log("ok      exported file is a PNG image with " + size);
' "$image"
