#!/usr/bin/env bash
# One upload of the built site (website/dist/) to Hostinger, for .github/workflows/website.yml.
# Each try runs in a job of its own, on a fresh GitHub runner: Hostinger's firewall sometimes
# doesn't answer one runner's address at all (the connection times out), and tries from the same
# runner then fail alike, while another runner usually gets through.
#
# Reads the secrets and variables named at the top of website.yml. Writes done=true to
# $GITHUB_OUTPUT once the site is up, or when there is nothing to upload to (the secrets aren't
# filled in yet), so the next try is skipped. Exits non-zero when this try failed.
set -euo pipefail

here=$(cd "$(dirname "$0")" && pwd)
try=${UPLOAD_TRY:-1}

# Empty or still CHANGE_ME (the placeholder they were created with): build only.
for value in "${SSH_KEY:-}" "${KNOWN_HOSTS:-}" "${HOSTINGER_SSH_HOST:-}" "${HOSTINGER_SSH_USER:-}"; do
  if [ -z "$value" ] || [ "$value" = CHANGE_ME ]; then
    echo "::warning::The Hostinger secrets or variables aren't filled in yet (see the top of website.yml): the site was built but not uploaded."
    echo "done=true" >> "$GITHUB_OUTPUT"
    exit 0
  fi
done

dir="$RUNNER_TEMP/ssh"
install -d -m 700 "$dir"
trap 'rm -rf "$dir"' EXIT
printf '%s\n' "$SSH_KEY" > "$dir/key"
printf '%s\n' "$KNOWN_HOSTS" > "$dir/known_hosts"
chmod 600 "$dir/key" "$dir/known_hosts"
ssh_opts="-i $dir/key -o IdentitiesOnly=yes -o UserKnownHostsFile=$dir/known_hosts -o StrictHostKeyChecking=yes -o ConnectTimeout=30"

# A second go from this runner after a short wait covers a moment's hiccup; a blocked address
# fails both, and the next job tries from another runner.
for wait in 20 0; do
  if SKIP_BUILD=1 SSH_OPTS="$ssh_opts" "$here/deploy.sh"; then
    echo "done=true" >> "$GITHUB_OUTPUT"
    echo "hybridslicer.de now shows ${SITE_VERSION:-the new build} (upload try $try)" >> "$GITHUB_STEP_SUMMARY"
    exit 0
  fi
  [ "$wait" = 0 ] || sleep "$wait"
done

# The runner's own address, to look up in Hostinger's firewall check (hPanel, or ask its support).
address=$(curl -fsS --max-time 10 https://api.ipify.org || echo "unknown")
echo "::warning::Upload try $try couldn't reach Hostinger from this runner ($address)."
exit 1
