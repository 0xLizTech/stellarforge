#!/usr/bin/env bash
# publish-preview.sh — Add or remove one pull request preview on the gh-pages branch.
#
# Usage:
#   scripts/publish-preview.sh <git-remote> <pr-number> <build-dir>
#   scripts/publish-preview.sh <git-remote> <pr-number> --remove
#
# The build directory comes from pull request code, so it is treated as data:
# it is copied, never executed, and may not contain symbolic links.

set -euo pipefail

remote="${1:?git remote}"
number="${2:?pull request number}"
source_dir="${3:?build directory or --remove}"

if [[ ! "$number" =~ ^[0-9]+$ ]]; then
  echo "error: pull request number must be digits, got '$number'" >&2
  exit 1
fi
if [[ "$source_dir" != "--remove" ]]; then
  if [[ ! -f "$source_dir/index.html" ]]; then
    echo "error: $source_dir has no index.html" >&2
    exit 1
  fi
  if [[ -n "$(find "$source_dir" -type l)" ]]; then
    echo "error: the preview build contains symbolic links" >&2
    exit 1
  fi
fi

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

# Retried because another pull request's preview may push first.
for attempt in 1 2 3 4 5; do
  site="$work/site-$attempt"
  heads=$(git ls-remote --heads "$remote" gh-pages)
  if [[ -n "$heads" ]]; then
    git clone --quiet --depth 1 --branch gh-pages "$remote" "$site"
  else
    git init --quiet "$site"
    git -C "$site" symbolic-ref HEAD refs/heads/gh-pages
    git -C "$site" remote add origin "$remote"
  fi

  target="$site/pr-$number"
  rm -rf "$target"
  if [[ "$source_dir" != "--remove" ]]; then
    cp -R "$source_dir" "$target"
    rm -rf "$target/.git"
  fi
  # Without this GitHub Pages hides directories that start with "_", like _next.
  touch "$site/.nojekyll"

  git -C "$site" add --all
  if git -C "$site" diff --cached --quiet; then
    echo "nothing to publish"
    exit 0
  fi
  git -C "$site" -c user.name="github-actions[bot]" \
    -c user.email="41898282+github-actions[bot]@users.noreply.github.com" \
    commit --quiet -m "chore: update preview for pull request $number"
  if git -C "$site" push --quiet origin gh-pages; then
    exit 0
  fi
  sleep "$attempt"
done

echo "error: could not push the preview after 5 attempts" >&2
exit 1
