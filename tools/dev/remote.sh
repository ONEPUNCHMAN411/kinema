# Sourced by kr and ks: server settings from ~/.kinema/remote.env, the first host that answers
# (LAN first, then Tailscale), and the Git Bash path fixes that remote paths need.
set -uo pipefail
# shellcheck disable=SC1090
. "$HOME/.kinema/remote.env"
export MSYS_NO_PATHCONV=1 MSYS2_ENV_CONV_EXCL='*'
export KINEMA_BLENDER_KEY KINEMA_BLENDER_REMOTE_EXE
KINEMA_BLENDER_REMOTE=""
for h in $KINEMA_HOSTS; do
  if ssh -i "$KINEMA_BLENDER_KEY" -o BatchMode=yes -o ConnectTimeout=4 "$h" true 2>/dev/null; then
    KINEMA_BLENDER_REMOTE="$h"
    break
  fi
done
if [ -z "$KINEMA_BLENDER_REMOTE" ]; then
  echo "no server answered: $KINEMA_HOSTS" >&2
  exit 3
fi
export KINEMA_BLENDER_REMOTE
