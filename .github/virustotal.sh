#!/usr/bin/env bash
# Sends QuickBar.exe of a release to VirusTotal and prints who doesn't like it. Changes nothing on GitHub.
# Needs VT_API_KEY and GH_TOKEN. TAG: which release, the latest one if it is empty.
set -euo pipefail
api=https://www.virustotal.com/api/v3
ask() { curl -fsS --retry 5 --retry-delay 20 -H "x-apikey: $VT_API_KEY" "$@"; }

tag=${TAG:-$(gh release view --json tagName --jq .tagName)}
work=$(mktemp -d)
gh release download "$tag" --pattern QuickBar.exe --dir "$work"
hash=$(sha256sum "$work/QuickBar.exe" | cut -d' ' -f1)
page=https://www.virustotal.com/gui/file/$hash

id=$(ask -F "file=@$work/QuickBar.exe" "$api/files" | jq -er .data.id)
# The free key allows four requests a minute, and new files wait in a queue.
for _ in {1..60}; do
  sleep 20
  ask "$api/analyses/$id" > "$work/report.json"
  status=$(jq -r .data.attributes.status "$work/report.json")
  [ "$status" = completed ] && break
done
[ "$status" = completed ] || { echo "::error::VirusTotal has not finished: $page"; exit 1; }

# The same count as on their page: whoever could not read the file is left out.
flagged=$(jq '.data.attributes.stats | .malicious + .suspicious' "$work/report.json")
total=$(jq '.data.attributes.stats | .malicious + .suspicious + .undetected + .harmless' "$work/report.json")
echo "QuickBar $tag: $flagged / $total, $page" | tee -a "${GITHUB_STEP_SUMMARY:-/dev/null}"
if [ "$flagged" -gt 0 ]; then
  jq -r '.data.attributes.results[] | select(.category == "malicious" or .category == "suspicious")
    | "- \(.engine_name): \(.result)"' "$work/report.json" | tee -a "${GITHUB_STEP_SUMMARY:-/dev/null}"
  # Not a failure: false alarms about a small unsigned exe must not paint a good release red.
  echo "::warning::$flagged of $total don't like the file, see docs/publishing.ru.md"
fi
