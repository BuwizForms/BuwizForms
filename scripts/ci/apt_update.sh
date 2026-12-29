#!/usr/bin/env bash
# Update apt's indexes without letting a third-party package source stop the job.
#
# GitHub's Ubuntu runner images ship source lists we never install from (Microsoft's, for example). apt-get update
# refreshes every one of them, so a 403 or broken InRelease answer there fails the job before the Ubuntu packages we do
# need can install. This script first sets aside every source list under /etc/apt/sources.list.d that names a URI outside
# Ubuntu's archive/security/ports hosts and the runner's own /etc/apt/apt-mirrors.txt mirror list, then retries the real
# update. A list may name another mirror file (Blacksmith's images do): it is Ubuntu's own only when every address in
# that file is an Ubuntu host. Sources are moved to APT_SOURCE_SET_ASIDE_DIR (not deleted), so the step is safe to run again.
set -euo pipefail

# The URI host, lower-case. mirror+file is reported as itself: it is apt's indirection to the runner mirror list.
apt_uri_host() {
  local uri="$1" rest host
  case "$uri" in
    mirror+file:*)
      printf '%s\n' "$uri"
      return
      ;;
    *://*)
      rest="${uri#*://}"
      rest="${rest#*@}"
      host="${rest%%/*}"
      host="${host%%:*}"
      printf '%s\n' "$host" | tr '[:upper:]' '[:lower:]'
      ;;
    *)
      printf '\n'
      ;;
  esac
}

# One awk reader for both apt source syntaxes: deb/deb-src one-line .list files and deb822 .sources files. It prints
# every URI token; a deb822 URIs field may continue on indented lines, and a .list entry may carry a bracketed option
# list before its URI.
apt_source_file_uris() {
  awk '
    function emit(line,   parts, count, i) {
      count = split(line, parts, /[[:space:]]+/)
      for (i = 1; i <= count; i++) {
        if (parts[i] != "") print parts[i]
      }
    }
    /^[[:space:]]*$/ { in_uris = 0; next }
    /^[[:space:]]*#/ { next }
    /^URIs:[[:space:]]*/ {
      in_uris = 1
      emit(substr($0, index($0, ":") + 1))
      next
    }
    /^[A-Za-z0-9-]+:/ { in_uris = 0; next }
    in_uris && /^[[:space:]]/ {
      emit($0)
      next
    }
    /^[[:space:]]*deb(-src)?[[:space:]]/ {
      uri = ""
      if ($2 ~ /^\[/) {
        for (i = 2; i <= NF; i++) {
          if ($i ~ /\]/) { uri = $(i + 1); break }
        }
      } else {
        uri = $2
      }
      if (uri != "") print uri
    }
  ' "$1"
}

# True for Ubuntu's own archive, security and ports hosts, country and cloud archive hosts included.
apt_host_is_ubuntus() {
  case "$1" in
    archive.ubuntu.com|security.ubuntu.com|ports.ubuntu.com|*.archive.ubuntu.com|*.ports.ubuntu.com) return 0 ;;
  esac
  return 1
}

# True when the mirror file $1 names at least one address and every address in it is http(s) on an Ubuntu host. A file
# that is missing or empty proves nothing, so it is not Ubuntu's.
apt_mirror_file_is_ubuntus() {
  local mirror_uri found=1
  [ -r "$1" ] || return 1
  while read -r mirror_uri _ || [ -n "$mirror_uri" ]; do
    case "$mirror_uri" in
      ''|\#*) continue ;;
      http://*|https://*) apt_host_is_ubuntus "$(apt_uri_host "$mirror_uri")" || return 1 ;;
      *) return 1 ;;
    esac
    found=0
  done < "$1"
  return "$found"
}

# True when the URI is one of Ubuntu's own hosts, the runner's apt-mirrors.txt, a mirror file that holds Ubuntu hosts
# only, or a host the runner image wrote into its apt-mirrors.txt.
apt_uri_allowed() {
  local uri="$1" host mirrors_file mirror_uri mirror_host
  case "$uri" in
    mirror+file:/etc/apt/apt-mirrors.txt)
      return 0
      ;;
    mirror+file:/*)
      mirrors_file="${uri#mirror+file:}"
      if apt_mirror_file_is_ubuntus "${mirrors_file#//}"; then return 0; fi
      return 1
      ;;
  esac
  host="$(apt_uri_host "$uri")"
  if apt_host_is_ubuntus "$host"; then return 0; fi
  mirrors_file="${APT_MIRRORS_FILE:-/etc/apt/apt-mirrors.txt}"
  if [ -r "$mirrors_file" ]; then
    while read -r mirror_uri _; do
      case "$mirror_uri" in
        ''|\#*) continue ;;
      esac
      mirror_host="$(apt_uri_host "$mirror_uri")"
      if [ -n "$host" ] && [ "$host" = "$mirror_host" ]; then
        return 0
      fi
    done < "$mirrors_file"
  fi
  return 1
}

# Move every source list in directory $1 that names a third-party URI out of apt's sight. $2 is the dry-run flag:
# anything but 0 only prints what would move. Files with no source URIs are left alone; a file with even one
# third-party URI is set aside whole (apt reads files, not individual lines of deb822 stanzas).
set_aside_third_party_source_lists() {
  local directory="${1:?source-list directory required}" dry_run="${2:-0}"
  local file uri bad_uris backup base dest n
  [ -d "$directory" ] || return 0
  while IFS= read -r file; do
    bad_uris=""
    while IFS= read -r uri; do
      if ! apt_uri_allowed "$uri"; then
        bad_uris="${bad_uris}${bad_uris:+ }$uri"
      fi
    done < <(apt_source_file_uris "$file")
    [ -n "$bad_uris" ] || continue

    if [ "$dry_run" != "0" ]; then
      echo "would set aside third-party apt source list: $file ($bad_uris)"
      continue
    fi
    backup="${APT_SOURCE_SET_ASIDE_DIR:-/var/tmp/buwiz-apt-sources-disabled}"
    mkdir -p "$backup"
    base="${file##*/}"
    dest="$backup/$base"
    n=1
    while [ -e "$dest" ] || [ -L "$dest" ]; do
      dest="$backup/$base.$n"
      n=$((n + 1))
    done
    mv "$file" "$dest"
    echo "set aside third-party apt source list: $file -> $dest ($bad_uris)"
  done < <(find "$directory" -mindepth 1 -maxdepth 1 \( -type f -o -type l \) -print | LC_ALL=C sort)
}

# True when apt failed, or when it returned 0 after reporting a failed fetch at the start of an output line. apt can
# return 0 for that partial update even though some Ubuntu index files did not download.
apt_update_needs_retry() {
  local status="${1:?apt exit status required}" output="${2-}" line
  if [ "$status" -ne 0 ]; then
    return 0
  fi
  while IFS= read -r line; do
    case "$line" in
      "E: Failed to fetch"*|"W: Failed to fetch"*) return 0 ;;
    esac
  done <<EOF
$output
EOF
  return 1
}

apt_update_with_retries() {
  local attempt pause output status
  pause="${APT_UPDATE_RETRY_PAUSE:-5}"
  for attempt in 1 2 3; do
    if output="$(apt-get update 2>&1)"; then
      status=0
    else
      status=$?
    fi
    if [ -n "$output" ]; then
      printf '%s\n' "$output"
    fi
    if ! apt_update_needs_retry "$status" "$output"; then
      return 0
    fi
    if [ "$attempt" -lt 3 ]; then
      echo "apt-get update failed (attempt $attempt of 3); retrying in ${pause}s" >&2
      sleep "$pause"
    fi
  done
  if [ "$status" -eq 0 ]; then
    # apt returned 0 with an index it could not fetch, three times: a partial update, which the bare call always
    # passed. Go on with a warning; the install that follows fails by itself if the missing index mattered.
    echo "::warning::apt-get update could not fetch every Ubuntu index after 3 attempts; going on with a partial update"
    return 0
  fi
  echo "apt-get update failed after 3 attempts; the remaining sources are Ubuntu's" >&2
  return 1
}

apt_update_main() {
  local mirrors
  for mirrors in /etc/apt/*mirrors*.txt; do
    [ -r "$mirrors" ] || continue
    echo "apt mirror list $mirrors:"
    cat "$mirrors"
    echo
  done
  set_aside_third_party_source_lists /etc/apt/sources.list.d 0
  apt_update_with_retries
}

if [[ "${BASH_SOURCE[0]}" == "$0" ]]; then
  apt_update_main "$@"
fi
