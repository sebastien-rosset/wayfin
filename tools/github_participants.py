#!/usr/bin/env python3
"""List the unique users who took part in a repository's issues and pull requests.

Reads every issue and pull request (open and closed) and counts, per account:
  issues      issues opened
  prs         pull requests opened
  issue_com   comments on issues
  pr_com      comments in a pull request's conversation
  line_com    inline review comments on a pull request's diff
  reviews     reviews submitted (approve, request changes, comment)
  commit_com  comments on commits
  reactions   emoji reactions on issues, pull requests and their comments

Edits, assignments and GitHub Discussions are not counted, nor are reactions
on a review's summary text, which the REST API does not list.

Needs the Python that mise.toml pins (`mise install`) and the GitHub CLI (`gh`),
signed in (`gh auth login`).

  python3 tools/github_participants.py                 this clone's repository
  python3 tools/github_participants.py OWNER/REPO      another one
  python3 tools/github_participants.py --csv /tmp/users.csv
  python3 tools/github_participants.py --since 2026-12-28
  python3 tools/github_participants.py --since 2026-12-28T13:37:00Z

--since counts only what was opened, written or reacted since then. A date or a
time without a zone is UTC. Later edits to older text are not counted.

The output names people's accounts, so keep CSV files out of the repository.
A run asks once per pull request for its reviews, so it takes some minutes.
"""

import argparse
import csv
import json
import subprocess
import sys
from collections import defaultdict
from datetime import datetime, timezone

COLUMNS = ["issues", "prs", "issue_com", "pr_com", "line_com", "reviews", "commit_com", "reactions"]
COMMENT_COLUMNS = ["issue_com", "pr_com", "line_com", "reviews", "commit_com"]
PAGE_SIZE = 100


def fetch_page(path):
    result = subprocess.run(["gh", "api", path], capture_output=True, text=True)
    if result.returncode != 0:
        # A partial list would look complete, so any failure stops the run.
        sys.exit(f"gh api {path} failed: {result.stderr.strip()}")
    return json.loads(result.stdout)


def fetch_all(path, fetch=fetch_page):
    """Every item of a list endpoint. Asks until a page comes back empty."""
    separator = "&" if "?" in path else "?"
    page = 1
    while True:
        items = fetch(f"{path}{separator}per_page={PAGE_SIZE}&page={page}")
        if not items:
            return
        yield from items
        page += 1


def parse_time(text):
    """An ISO 8601 date or time, as given by a person or by GitHub. UTC unless it says."""
    time = datetime.fromisoformat(text)
    return time if time.tzinfo else time.replace(tzinfo=timezone.utc)


def collect(repo, since=None, fetch=fetch_page):
    """Returns {login: {"type": str, column: count, ...}}."""
    users = {}

    def recent(time):
        return since is None or parse_time(time) >= since

    def add(item, column):
        """Counts the item if it is recent enough, and says whether it did."""
        time = item.get("submitted_at") or item.get("created_at")
        if time and not recent(time):
            return False
        user = item.get("user") or {"login": "ghost", "type": "Deleted"}
        entry = users.setdefault(
            user["login"], defaultdict(int, type=user.get("type", "User"))
        )
        entry[column] += 1
        return True

    def log(message):
        print(message, file=sys.stderr)

    base = f"repos/{repo}"
    reacted = []  # reaction lists of the items that have any

    def note_reactions(item, path):
        # Listings carry a count, so most items need no request of their own.
        if item.get("reactions", {}).get("total_count"):
            reacted.append(f"{base}/{path}/reactions")

    pull_numbers = set()
    reviewable = []  # pull requests that may hold a recent enough review
    issue_count = 0
    for item in fetch_all(f"{base}/issues?state=all", fetch):
        note_reactions(item, f"issues/{item['number']}")
        if "pull_request" in item:
            pull_numbers.add(item["number"])
            # A review moves the update time, so older ones need no request.
            if since is None or recent(item["updated_at"]):
                reviewable.append(item["number"])
            add(item, "prs")
        else:
            issue_count += 1
            add(item, "issues")
    log(f"{issue_count} issues, {len(pull_numbers)} pull requests")

    total = 0
    for item in fetch_all(f"{base}/issues/comments", fetch):
        # The issue list says which numbers are pull requests.
        number = int(item["issue_url"].rsplit("/", 1)[1])
        total += add(item, "pr_com" if number in pull_numbers else "issue_com")
        note_reactions(item, f"issues/comments/{item['id']}")
    log(f"{total} conversation comments")

    for name, path, column in [
        ("inline review comments", "pulls/comments", "line_com"),
        ("commit comments", "comments", "commit_com"),
    ]:
        total = 0
        for item in fetch_all(f"{base}/{path}", fetch):
            total += add(item, column)
            note_reactions(item, f"{path}/{item['id']}")
        log(f"{total} {name}")

    total = 0
    for done, number in enumerate(sorted(reviewable), 1):
        for item in fetch_all(f"{base}/pulls/{number}/reviews", fetch):
            # An unsubmitted draft review is visible only to its author.
            if item.get("state") != "PENDING":
                total += add(item, "reviews")
        if done % 50 == 0:
            log(f"reviews: {done}/{len(reviewable)} pull requests")
    log(f"{total} reviews")

    total = 0
    for path in reacted:
        for item in fetch_all(path, fetch):
            total += add(item, "reactions")
    log(f"{total} reactions")
    return users


def rows(users):
    """One row per user, those who commented most first."""
    result = [
        {"login": login, "type": entry["type"], **{c: entry[c] for c in COLUMNS}}
        for login, entry in users.items()
    ]
    result.sort(
        key=lambda r: (-sum(r[c] for c in COMMENT_COLUMNS), r["login"].lower())
    )
    return result


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    # `gh api` fills these placeholders from the current clone.
    parser.add_argument(
        "repo", nargs="?", default="{owner}/{repo}", help="OWNER/REPO (default: this clone)"
    )
    parser.add_argument("--csv", metavar="FILE", help="also write the table as CSV")
    parser.add_argument(
        "--since", metavar="DATE", type=parse_time, help="only activity from this date or time on"
    )
    args = parser.parse_args()

    table = rows(collect(args.repo, args.since))
    header = ["login", "type", *COLUMNS]
    widths = [max(len(str(r[h])) for r in [*table, {h: h}]) for h in header]
    for row in [dict(zip(header, header)), *table]:
        print("  ".join(str(row[h]).ljust(w) for h, w in zip(header, widths)).rstrip())
    commenters = [r for r in table if any(r[c] for c in COMMENT_COLUMNS)]
    only_reacted = [
        r for r in table if r["reactions"] and not any(r[c] for c in COLUMNS[:-1])
    ]
    print(
        f"\n{len(table)} unique users, {len(commenters)} of whom commented or reviewed, "
        f"{len(only_reacted)} of whom only reacted"
    )

    if args.csv:
        with open(args.csv, "w", newline="", encoding="utf-8") as file:
            writer = csv.DictWriter(file, fieldnames=header)
            writer.writeheader()
            writer.writerows(table)


if __name__ == "__main__":
    main()
