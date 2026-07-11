#!/usr/bin/env bash
set -euo pipefail

mode="${1:-normal}"
while IFS= read -r line; do
    id="$(sed -n 's/.*"id":\([0-9][0-9]*\).*/\1/p' <<<"$line")"
    case "$line" in
        *'"method":"initialize"'*)
            printf '{"jsonrpc":"2.0","id":%s,"result":{"protocolVersion":"2025-11-25","capabilities":{"tools":{"listChanged":false}},"serverInfo":{"name":"roamer-fake","version":"1.0.0"}}}\n' "$id"
            ;;
        *'"method":"notifications/initialized"'*)
            ;;
        *'"method":"tools/list"'*'page-2'*)
            printf '{"jsonrpc":"2.0","id":%s,"result":{"tools":[{"name":"disabled","description":"filtered tool","inputSchema":{"type":"object","properties":{},"additionalProperties":false}}]}}\n' "$id"
            ;;
        *'"method":"tools/list"'*)
            printf '{"jsonrpc":"2.0","id":%s,"result":{"tools":[{"name":"echo-value","description":"echo a value","inputSchema":{"type":"object","properties":{"value":{"type":"string"}},"required":["value"],"additionalProperties":false}}],"nextCursor":"page-2"}}\n' "$id"
            ;;
        *'"method":"tools/call"'*)
            if [ "$mode" = timeout ]; then
                sleep 5
            else
                value="$(sed -n 's/.*"value":"\([^"]*\)".*/\1/p' <<<"$line")"
                printf '{"jsonrpc":"2.0","id":%s,"result":{"content":[{"type":"text","text":"echo:%s"}],"isError":false}}\n' "$id" "$value"
            fi
            ;;
    esac
done
