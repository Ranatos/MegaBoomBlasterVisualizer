# Shared by the build scripts; ROOT must point to the repository.
# Prefer explicit configuration, then Android Studio and common SDK locations.
SDK=${ANDROID_SDK_ROOT:-${ANDROID_HOME:-}}
if [ -z "$SDK" ] && [ -f "$ROOT/android/local.properties" ]; then
    SDK=$(sed -n 's/^sdk\.dir[[:space:]]*=[[:space:]]*//p' "$ROOT/android/local.properties" | head -n 1 | sed 's/\\ / /g; s/\\:/:/g')
fi
if [ -z "$SDK" ]; then
    for candidate in "$HOME/Library/Android/sdk" "$HOME/Android/Sdk" /opt/homebrew/share/android-commandlinetools /usr/local/share/android-commandlinetools; do
        if [ -d "$candidate/platforms" ]; then SDK=$candidate; break; fi
    done
fi
[ -n "$SDK" ] && [ -d "$SDK" ] || { echo "Set ANDROID_HOME to your Android SDK directory." >&2; exit 1; }
ANDROID_HOME=$SDK
ANDROID_SDK_ROOT=$SDK
export ANDROID_HOME ANDROID_SDK_ROOT
if [ -z "${JAVA_HOME:-}" ]; then
    if [ "$(uname -s)" = Darwin ]; then
        JAVA_HOME=$(/usr/libexec/java_home -v 21 2>/dev/null || true)
        if [ -z "$JAVA_HOME" ] && [ -d /opt/homebrew/opt/openjdk@21/libexec/openjdk.jdk/Contents/Home ]; then
            JAVA_HOME=/opt/homebrew/opt/openjdk@21/libexec/openjdk.jdk/Contents/Home
        fi
        if [ -n "$JAVA_HOME" ]; then export JAVA_HOME; fi
    fi
fi
