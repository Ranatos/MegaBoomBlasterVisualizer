#!/bin/sh
set -eu
ROOT=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
. "$ROOT/tools/android-env.sh"
KEYSTORE=${1:-$HOME/.android/megaboomblaster-release.p12}
KEY_ALIAS=${KEY_ALIAS:-megaboomblaster}
APKSIGNER="$SDK/build-tools/34.0.0/apksigner"
INPUT="$ROOT/android/build/outputs/apk/release/MegaBoomBlasterVisualizer-release-unsigned.apk"
OUTPUT="$ROOT/android/build/outputs/apk/megaboomblaster-visualizer-release.apk"
[ -f "$KEYSTORE" ] || { echo "Keystore not found: $KEYSTORE" >&2; exit 1; }
[ -x "$APKSIGNER" ] || { echo "Install Android Build Tools 34.0.0: $APKSIGNER" >&2; exit 1; }
(cd "$ROOT/android" && ./gradlew assembleRelease)
# apksigner prompts for passwords locally; never store them in the repository.
"$APKSIGNER" sign --ks "$KEYSTORE" --ks-type PKCS12 --ks-key-alias "$KEY_ALIAS" \
    --min-sdk-version 23 --v1-signing-enabled true --v2-signing-enabled true \
    --out "$OUTPUT" "$INPUT"
"$APKSIGNER" verify --min-sdk-version 23 --verbose --print-certs "$OUTPUT"
echo "Signed APK: $OUTPUT"
