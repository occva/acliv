#!/usr/bin/env bash
set -euo pipefail
umask 077

die() { echo "$*" >&2; exit 1; }

settings=(BIND_HOST ACLIV_PORT ACLIV_IMAGE ACLIV_UPDATE_CHANNEL ACLIV_DATA_VOLUME ACLIV_RUN_AS_ROOT
  ACLIV_WEB_USERNAME ACLIV_WEB_PASSWORD ACLIV_WEB_SKILL_ALLOW_HTTP ACLIV_TOKEN TZ HOST_HOME
  CLAUDE_DIR CODEX_DIR GEMINI_DIR OPENCLAW_DIR OPENCODE_DIR PI_DIR OMP_DIR DSH_DIR HERMES_DIR)

# Read settings as data, never execute a saved .env as shell code.
load_config() {
  local key value
  [[ -f .env ]] || return 0
  while IFS='=' read -r key value || [[ -n $key ]]; do
    [[ $key =~ ^[A-Z_]+$ && " ${settings[*]} " == *" $key "* ]] || continue
    if [[ ! -v $key ]]; then printf -v "$key" '%s' "$value"; fi
  done < .env
}

save_config() {
  local key
  for key in "${settings[@]}"; do
    [[ ${!key:-} != *[[:cntrl:]]* ]] || die "Invalid $key"
    printf '%s=%s\n' "$key" "${!key:-}"
  done > "$work/env"
}

# Mount only known sessions and metadata, never credentials from a tool root.
mount_data() {
  local relative path
  for relative in "$@"; do
    path=$root/$relative
    [[ -e $path ]] || continue
    if [[ $provider == hermes && ! -f $path ]]; then continue; fi
    [[ $(realpath -e -- "$path") == "$path" && $path != *:* ]] || die "Invalid or linked path: $path"
    mounts+=(-v "$path:/host-data/$provider/$prefix$relative:ro")
  done
}

provider_mounts() {
  local provider key root agent prefix profile
  if [[ -z ${HERMES_DIR:-} && -n ${HERMES_HOME:-} ]] &&
    [[ -f $HERMES_HOME/state.db || -d $HERMES_HOME/profiles ]]; then
    HERMES_DIR=$HERMES_HOME
  fi
  for provider in claude codex gemini openclaw opencode pi omp dsh hermes; do
    prefix=''
    key=${provider^^}_DIR
    root=${!key:-$HOST_HOME/.$provider}
    if [[ $provider == opencode && -z ${OPENCODE_DIR:-} ]]; then
      root=$HOST_HOME/.local/share/opencode
      [[ -d $root ]] || root=$HOST_HOME/.config/opencode
    fi
    [[ $root != off && -d $root ]] || continue
    root=$(realpath -e -- "$root")
    case $provider in
      claude) mount_data projects history.jsonl ;;
      codex) mount_data sessions archived_sessions session_index.jsonl history.jsonl state_5.sqlite{,-wal,-shm} ;;
      gemini) mount_data tmp projects.json ;;
      openclaw)
        for agent in "$root"/agents/*; do
          [[ -d $agent ]] || continue
          mount_data "agents/${agent##*/}/sessions" "agents/${agent##*/}/agent/openclaw-agent.sqlite"{,-wal,-shm}
        done ;;
      opencode) mount_data storage opencode{,-next}.db{,-wal,-shm} ;;
      pi|omp) mount_data agent/sessions ;;
      dsh) mount_data sessions ;;
      hermes)
        if [[ ${root%/*} == */profiles ]]; then prefix="profiles/${root##*/}/"; fi
        if [[ -f $root/state.db ]]; then mount_data state.db{,-wal,-shm}; fi
        for profile in "$root"/profiles/*; do
          [[ -f $profile/state.db ]] || continue
          mount_data "profiles/${profile##*/}/state.db"{,-wal,-shm}
        done ;;
    esac
  done
}

# A previous single-service installation can reuse its existing named volume.
find_previous() {
  old=$(docker ps -aq --filter "name=^/${name}$")
  if [[ -n $old ]]; then
    [[ $(docker inspect -f '{{index .Config.Labels "io.acliv.config"}}' "$old") == "$PWD/.env" ]] || die "Container $name is already in use"
  elif [[ -f .env ]]; then
    old=$(docker ps -aq --filter "label=com.docker.compose.project.working_dir=$PWD" --filter label=com.docker.compose.service=acliv-web)
    if [[ -n $old ]]; then
      [[ ! -f docker-compose.override.yml && ! -f docker-compose.override.yaml ]] || die 'Migrate custom container settings manually before replacing this deployment.'
      ACLIV_DATA_VOLUME=$(docker inspect -f '{{range .Mounts}}{{if eq .Destination "/app/data"}}{{.Name}}{{end}}{{end}}' "$old")
      [[ -n $ACLIV_DATA_VOLUME ]] || die 'Existing deployment does not use a named data volume'
    fi
  fi
}

wait_for_web() {
  local deadline=$((SECONDS + 60)) state
  while (( SECONDS < deadline )); do
    state=$(docker inspect -f '{{.State.Status}} {{.State.Health.Status}}' "$name") || return 1
    case $state in
      'running healthy') return 0 ;;
      'running starting') sleep 1 ;;
      *) return 1 ;;
    esac
  done
  return 1
}

cleanup() {
  if [[ $installed == false ]]; then
    if [[ -s $work/cid ]]; then docker rm -f "$(<"$work/cid")" >/dev/null; fi
    if [[ -n $previous_name ]]; then
      docker rename "$old" "$previous_name"
      if [[ $was_running == true ]]; then docker start "$old" >/dev/null; fi
      echo "Restored $previous_name" >&2
    fi
  fi
  rm -rf -- "$work"
}

main() {
  local base=/opt/acliv version
  if (( EUID != 0 )); then base=$HOME/acliv; fi
  mkdir -p "${ACLIV_INSTALL_DIR:-$base}/deploy"
  cd "${ACLIV_INSTALL_DIR:-$base}/deploy"
  exec 9<.
  flock -n 9 || die 'Installation already running'
  name=${ACLIV_CONTAINER_NAME:-acliv}
  [[ $name =~ ^[a-zA-Z0-9][a-zA-Z0-9_-]*$ ]] || die 'Invalid container name'
  load_config
  find_previous
  BIND_HOST=${BIND_HOST:-0.0.0.0}
  ACLIV_PORT=${ACLIV_PORT:-17860}
  ACLIV_DATA_VOLUME=${ACLIV_DATA_VOLUME:-${name}_app_data}
  [[ $ACLIV_DATA_VOLUME =~ ^[a-zA-Z0-9][a-zA-Z0-9_.-]+$ ]] || die 'Expected a named Docker data volume'
  ACLIV_IMAGE=${ACLIV_IMAGE:-ghcr.io/occva/acliv}
  ACLIV_WEB_USERNAME=${ACLIV_WEB_USERNAME:-admin}
  ACLIV_WEB_SKILL_ALLOW_HTTP=${ACLIV_WEB_SKILL_ALLOW_HTTP:-0}
  ACLIV_WEB_PASSWORD=${ACLIV_WEB_PASSWORD:-$(od -An -N16 -tx1 /dev/urandom | tr -d ' \n')}
  ACLIV_TOKEN=${ACLIV_TOKEN:-$(od -An -N32 -tx1 /dev/urandom | tr -d ' \n')}
  ACLIV_RUN_AS_ROOT=${ACLIV_RUN_AS_ROOT:-0}
  TZ=${TZ:-Asia/Shanghai}
  if [[ -z ${HOST_HOME:-} && -n ${SUDO_USER:-} ]]; then HOST_HOME=$(getent passwd "$SUDO_USER" | cut -d: -f6); fi
  HOST_HOME=${ACLIV_HOST_HOME:-${HOST_HOME:-$HOME}}
  mounts=()
  provider_mounts

  version=${ACLIV_VERSION:-${ACLIV_UPDATE_CHANNEL:-stable}}
  version=${version#v}
  ACLIV_UPDATE_CHANNEL=stable
  if [[ $version == latest || $version == sha-* ]]; then
    ACLIV_UPDATE_CHANNEL=latest
  elif [[ $version == stable && $ACLIV_IMAGE == ghcr.io/occva/acliv ]]; then
    version=$(curl -fsS --max-time 20 -o /dev/null -w '%{redirect_url}' https://github.com/occva/acliv/releases/latest)
    version=${version##*/v}
  fi
  [[ $version =~ ^(stable|latest|sha-[0-9a-f]+|[0-9]+\.[0-9]+\.[0-9]+)$ ]] || die "Invalid version: $version"
  docker pull -q "$ACLIV_IMAGE:$version"

  work=$(mktemp -d .install.XXXXXXXX)
  installed=false previous_name=''
  trap cleanup EXIT
  save_config
  if [[ -n $old ]]; then
    was_running=$(docker inspect -f '{{.State.Running}}' "$old")
    original=$(docker inspect -f '{{.Name}}' "$old")
    docker rename "$old" "$name-previous-$$"
    previous_name=${original#/}
    docker stop "$old" >/dev/null
  fi
  docker run -d --name "$name" --cidfile "$work/cid" --restart unless-stopped \
    --label "io.acliv.config=$PWD/.env" --env-file "$work/env" \
    -p "$BIND_HOST:$ACLIV_PORT:17860" -v "$ACLIV_DATA_VOLUME:/app/data" \
    -e ACLIV_PORT=17860 -e ACLIV_WEB_AUTH_ENABLED=1 -e "ACLIV_IMAGE_TAG=$version" \
    -e ACLIV_OPENCODE_DIR=/host-data/opencode "${mounts[@]}" "$ACLIV_IMAGE:$version" >/dev/null
  wait_for_web || die "Startup failed. Check provider permissions and port $ACLIV_PORT."
  mv "$work/env" .env
  installed=true
  if [[ -n $old ]]; then docker rm "$old" >/dev/null; fi
  local host=$BIND_HOST
  if [[ $host == 0.0.0.0 ]]; then host=$(hostname -I | awk '{print $1}'); fi
  echo "ACLIV $version: http://$host:$ACLIV_PORT/"
  echo "Username: $ACLIV_WEB_USERNAME"
  echo "Credentials: $PWD/.env (ACLIV_WEB_PASSWORD, ACLIV_TOKEN)"
}
main
