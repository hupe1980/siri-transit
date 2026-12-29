#!/bin/sh
# Fetches what the reference tests need into reference/ (not tracked, never published):
# the official schemas and examples, and one snapshot of each open feed.
set -eu
cd "$(dirname "$0")/.."
ref=reference
mkdir -p "$ref/feeds"
[ -d "$ref/SIRI" ] || git clone -q https://github.com/TransmodelEcosystem/SIRI "$ref/SIRI"
git -C "$ref/SIRI" fetch -q --tags
git -C "$ref/SIRI" checkout -q 4c3454de 2>/dev/null || git -C "$ref/SIRI" checkout -q refs/tags/v2.3
# Entur allows four requests a minute without a subscription.
for service in et vm sx; do
    [ -f "$ref/feeds/$service.xml" ] ||
        curl -fsS --compressed -o "$ref/feeds/$service.xml" "https://api.entur.io/realtime/v1/rest/$service?maxSize=1500"
done
