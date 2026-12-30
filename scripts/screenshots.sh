#!/usr/bin/env bash
# Draws screenshots for the App Store, 2880 × 1800, into target/app-store. The records in
# them are made up, so there is no artwork to clear.
set -euo pipefail
cd "$(dirname "$0")/.."
VINYL_APP_STORE=target/app-store cargo test --locked --test snapshots
open target/app-store
