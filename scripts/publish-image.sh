#!/usr/bin/env bash
set -euo pipefail

case "$GITHUB_REF_NAME" in
  develop) channel=dev ;;
  stage) channel=stage ;;
  main) channel=prod ;;
  *) echo "Image publishing requires develop, stage, or main." >&2; exit 1 ;;
esac

# Pinned instead of derived from the repo name: the repo is renamed, and k8s-gitops deploys the ever-pinler* images.
image_name="${IMAGE_NAME:-ever-pinler}"
image="ghcr.io/${GITHUB_REPOSITORY_OWNER,,}/${image_name,,}${IMAGE_SUFFIX:-}"
immutable="$image:sha-$GITHUB_SHA"
package_url="$GITHUB_API_URL/orgs/$GITHUB_REPOSITORY_OWNER/packages/container/${image##*/}"
metadata=$(mktemp)
trap 'rm -f -- "$metadata"' EXIT

check_visibility() {
  [[ "$GITHUB_REPOSITORY_OWNER" == "ever-co" ]] || return 0
  local status
  status=$(curl --silent --show-error --retry 3 --max-time 30 --output "$metadata" --write-out '%{http_code}' \
    -H "Authorization: Bearer $GH_TOKEN" -H 'Accept: application/vnd.github+json' "$package_url")
  if [[ "$1" == "before" && "$status" == 404 ]]; then return 0; fi
  if [[ "$status" != 200 ]] || ! jq -e '.visibility == "private"' "$metadata" >/dev/null; then
    echo "Could not confirm private visibility for ${image##*/} (HTTP $status)." >&2
    return 1
  fi
}

check_visibility before
if ! docker buildx imagetools inspect "$immutable" >/dev/null 2>&1; then
  docker buildx build --platform linux/amd64 --file "$DOCKERFILE" \
    --label "org.opencontainers.image.source=https://github.com/$GITHUB_REPOSITORY" \
    --label "org.opencontainers.image.revision=$GITHUB_SHA" --tag "$immutable" --push .
fi
check_visibility after
digest=$(docker buildx imagetools inspect "$immutable" | awk '$1 == "Digest:" && !found {print $2; found=1}')
[[ "$digest" =~ ^sha256:[0-9a-f]{64}$ ]] || { echo "Missing registry digest for $immutable." >&2; exit 1; }
echo "Published $image@$digest"

# A slower build cannot overwrite a newer commit's deployment tag.
tip=$(git ls-remote --exit-code origin "refs/heads/$GITHUB_REF_NAME" | cut -f1)
if [[ "$tip" != "$GITHUB_SHA" ]]; then
  echo "Branch advanced during the build. The commit digest remains available."
  exit 0
fi
docker buildx imagetools create --prefer-index=false --tag "$image:$channel" "$image@$digest"
promoted=$(docker buildx imagetools inspect "$image:$channel" | awk '$1 == "Digest:" && !found {print $2; found=1}')
[[ "$promoted" == "$digest" ]] || { echo "Registry channel digest did not match the build." >&2; exit 1; }
echo "$image:$channel -> $digest"
