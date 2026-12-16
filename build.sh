#!/bin/zsh
# Build and run WinterIsComing
cd "$(dirname "$0")"
cargo build --release -p winter-app || exit 1
echo "Build succeeded ❄︎  Use the ❄︎ menu bar icon to pause, change the snowfall or quit"
target/release/winter-is-coming "$@"
