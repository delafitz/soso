#!/bin/sh
# Install soso as the greetd greeter. Run from the repo root with sudo:
#
#     sudo ./deploy.sh
#
# Build first (as your normal user, NOT root, so target/ stays yours):
#
#     cargo build --release
#
# One-time setup (not done here — run once by hand):
#
#   1. Create the writable state dir for the "Last login" line:
#        sudo install -d -o greeter -g greeter /var/cache/soso
#
#   2. Point greetd at soso in /etc/greetd/config.toml:
#        [default_session]
#        command = "cage -s -- soso --config /etc/greetd/soso.toml"
#        user = "greeter"
set -eu

if [ ! -f target/release/soso ]; then
    echo "deploy.sh: target/release/soso not found — run 'cargo build --release' first" >&2
    exit 1
fi

install -Dm755 target/release/soso /usr/local/bin/soso
install -Dm644 soso.toml /etc/greetd/soso.toml
install -Dm644 style.css /etc/greetd/soso.css

echo "soso installed: /usr/local/bin/soso, /etc/greetd/soso.toml, /etc/greetd/soso.css"
