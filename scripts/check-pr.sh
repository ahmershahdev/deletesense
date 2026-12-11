#!/usr/bin/env bash
set -euo pipefail

base="${1:-origin/main}"
max_pr=400
max_commit=250
failed=0

exclude=(
  ':(exclude,glob)**/package-lock.json'
  ':(exclude,glob)**/Cargo.lock'
  ':(exclude,glob)**/uv.lock'
  ':(exclude,glob)**/generated/**'
  ':(exclude,glob)**/mvnw'
  ':(exclude,glob)**/mvnw.cmd'
)

fail() {
  echo "FAIL: $1"
  failed=1
}

count_lines() {
  awk '{ total += $1 + $2 } END { print total + 0 }'
}

check_attribution() {
  if grep -qiE '^[^[:alnum:]]*(co-authored-by:|generated (by|with) )' <<<"$2"; then
    fail "$1 contains an attribution line"
  fi
}

total=$(git diff --numstat "$base...HEAD" -- . "${exclude[@]}" | count_lines)
echo "Pull request: $total of $max_pr changed lines"
if ((total > max_pr)); then
  fail "the pull request is too large; split it"
fi

commits=$(git rev-list --no-merges --reverse "$base..HEAD")
if [[ -z "$commits" ]]; then
  fail "there are no commits to check"
fi

for commit in $commits; do
  subject=$(git log -1 --format=%s "$commit")
  lines=$(git show --numstat --format= "$commit" -- . "${exclude[@]}" | count_lines)
  echo "${commit:0:7}: $lines lines, $subject"
  if ((lines > max_commit)); then
    fail "${commit:0:7} has more than $max_commit changed lines"
  fi
  if ((${#subject} > 72)); then
    fail "${commit:0:7} has a subject longer than 72 characters"
  fi
  if [[ "$subject" == *. ]]; then
    fail "${commit:0:7} has a subject that ends with a full stop"
  fi
  check_attribution "${commit:0:7}" "$(git log -1 --format=%B "$commit")"
done

check_attribution "the pull request description" "${PR_BODY:-}"
exit "$failed"
