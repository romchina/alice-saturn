#!/usr/bin/env bash
set -euo pipefail

GAME="ayumi-live-256"
SDK_ROOT="${SATURN_SDK_ROOT:-}"
RUN=0
IMAGE_NAME="segasaturn-rust-toolchain:latest"
VOLUME_NAME="segasaturn-cargo-cache"
PROJECT_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

while [ $# -gt 0 ]; do
  case "$1" in
    --game) GAME="$2"; shift 2 ;;
    --sdk) SDK_ROOT="$2"; shift 2 ;;
    --run) RUN=1; shift ;;
    -h|--help)
      echo "Usage: $0 [--game <name>] [--sdk <path/to/segasaturn-rust>] [--run]"
      exit 0
      ;;
    *)
      echo "Unknown option: $1" >&2
      exit 1
      ;;
  esac
done

if [ -z "${SDK_ROOT}" ]; then
  PARENT_DIR="$(dirname "${PROJECT_ROOT}")"
  GRANDPARENT_DIR="$(dirname "${PARENT_DIR}")"
  for cand in "${PARENT_DIR}/segasaturn-rust" "${GRANDPARENT_DIR}/segasaturn-rust"; do
    if [ -f "${cand}/docker/build-saturn.sh" ]; then
      SDK_ROOT="${cand}"
      break
    fi
  done
fi

if [ -z "${SDK_ROOT}" ] || [ ! -f "${SDK_ROOT}/docker/build-saturn.sh" ]; then
  cat >&2 <<'EOF'
Error: Sega Saturn Rust SDK ('segasaturn-rust') not found.
Clone https://github.com/romchina/segasaturn-rust and either:
  1) pass --sdk <path/to/segasaturn-rust>,
  2) export SATURN_SDK_ROOT=<path/to/segasaturn-rust>, or
  3) place segasaturn-rust alongside this repository.
EOF
  exit 1
fi
SDK_ROOT="$(cd "${SDK_ROOT}" && pwd)"

CD_STAGE="${PROJECT_ROOT}/games/${GAME}/cd_stage"
AUDIO_STAGE="${PROJECT_ROOT}/games/${GAME}/audio_stage"
OUT_DIR="${PROJECT_ROOT}/out"
if [ ! -d "${CD_STAGE}" ]; then
  echo "Error: staged CD directory not found: ${CD_STAGE} (see games/${GAME}/README.md)" >&2
  exit 1
fi
mkdir -p "${OUT_DIR}"

ISO_VOLID="$(echo "${GAME}" | tr '[:lower:]' '[:upper:]' | sed 's/[^A-Z0-9_]/_/g' | cut -c1-16)"
NATIVE_ISO2BIN="${SDK_ROOT}/tools/iso2bin2352/target/release/iso2bin2352"
SKIP_BIN2352=0
if [ -x "${NATIVE_ISO2BIN}" ]; then
  SKIP_BIN2352=1
fi

DOCKER_ENV=(
  -e "WORKSPACE=/workspace"
  -e "SDK_DIR=/sdk"
  -e "PROJECT_MANIFEST=/workspace/Cargo.toml"
  -e "CD_SRC_DIR=/workspace/games/${GAME}/cd_stage"
  -e "OUT_DIR=/workspace/out"
  -e "OUT_PREFIX=${GAME}"
  -e "ISO_VOLID=${ISO_VOLID}"
  -e "SKIP_BIN2352=${SKIP_BIN2352}"
  -e "CARGO_TARGET_DIR=/workspace/target"
)
HAS_AUDIO=0
if [ -d "${AUDIO_STAGE}" ] && compgen -G "${AUDIO_STAGE}/*.wav" >/dev/null; then
  HAS_AUDIO=1
fi
if [ "${HAS_AUDIO}" = "1" ] && [ "${SKIP_BIN2352}" = "0" ]; then
  DOCKER_ENV+=(-e "AUDIO_DIR=/workspace/games/${GAME}/audio_stage")
fi

echo "=== Building alice-saturn for game '${GAME}' (VOLID=${ISO_VOLID}, SDK=${SDK_ROOT}) ==="
docker run --rm --entrypoint bash \
  -v "${PROJECT_ROOT}:/workspace" \
  -v "${SDK_ROOT}:/sdk" \
  -v "${VOLUME_NAME}:/root/.cargo/registry" \
  "${DOCKER_ENV[@]}" \
  "${IMAGE_NAME}" /sdk/docker/build-saturn.sh alice-saturn

OUT_ISO="${OUT_DIR}/${GAME}.iso"
OUT_BIN="${OUT_DIR}/${GAME}.bin"
OUT_CUE="${OUT_DIR}/${GAME}.cue"

if [ "${SKIP_BIN2352}" = "1" ]; then
  echo "Converting ${GAME}.iso -> MODE1/2352 BIN/CUE with native iso2bin2352..."
  if [ "${HAS_AUDIO}" = "1" ]; then
    "${NATIVE_ISO2BIN}" "${OUT_ISO}" "${OUT_BIN}" "${OUT_CUE}" --audio-dir "${AUDIO_STAGE}"
  else
    "${NATIVE_ISO2BIN}" "${OUT_ISO}" "${OUT_BIN}" "${OUT_CUE}"
  fi
fi

if [ "${RUN}" = "1" ]; then
  echo "Launching Mednafen: ${OUT_CUE}"
  mednafen -ss.region_autodetect 0 -ss.region_default jp -ss.cart extram4 -ss.xscale 2 -ss.yscale 2 "${OUT_CUE}"
fi
