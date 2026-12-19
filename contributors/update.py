#!/usr/bin/env python3
"""Make contributors/contributors.json, the credits the About window shows.

Everyone with a commit or a merged pull request on main is credited by GitHub username. A
display or real name is shown only when contributors/people.toml has an entry for that
username (see the notes at the top of that file). AI models are credited from the
Co-Authored-By lines of the commits.

Run it from anywhere in the repository before a release, with `gh` signed in:

    python3 contributors/update.py

It needs git, gh and Python 3.11 or newer (for tomllib). Bots are left out.
"""

import collections
import datetime
import json
import pathlib
import re
import subprocess
import tomllib

REPO = "Jorgen-VikingGod/HybridSlicer"
HERE = pathlib.Path(__file__).resolve().parent
ROOT = HERE.parent


def run(*args):
    return subprocess.run(args, cwd=ROOT, check=True, capture_output=True, text=True).stdout


def is_bot(login):
    return not login or login.endswith("[bot]")


def main():
    people = tomllib.loads((HERE / "people.toml").read_text()).get("people", {})
    run("git", "fetch", "-q", "origin", "main")
    head = run("git", "rev-parse", "origin/main").strip()
    head_date = run("git", "show", "-s", "--format=%cI", head).strip()

    # Which GitHub account each commit belongs to: git only knows names and email addresses.
    login_of = {}
    for line in run("gh", "api", "--paginate", f"repos/{REPO}/commits?sha={head}&per_page=100", "--jq", '.[] | [.sha, (.author.login // "")] | @tsv').splitlines():
        sha, _, login = line.partition("\t")
        login_of[sha] = login

    people_rows = collections.OrderedDict()
    models = collections.OrderedDict()
    total = 0
    unattributed = 0

    def row(login):
        return people_rows.setdefault(login, {"login": login, "prs": 0, "commits": 0, "lines_added": 0, "lines_deleted": 0, "binary_added": 0, "binary_deleted": 0, "first_commit": "", "last_commit": ""})

    # Oldest first, so the first commit seen is the first one, and merge commits left out:
    # their changes are counted in the commits they bring in.
    log = run("git", "log", "--reverse", "--no-merges", "--format=%x00%H%x01%aI%x01%B%x01", "--numstat", "--summary", head)
    for entry in log.split("\0")[1:]:
        sha, date, body, changes = entry.split("\x01", 3)
        # In UTC, as the About window expects.
        date = datetime.datetime.fromisoformat(date.strip()).astimezone(datetime.timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")
        added = deleted = binary_added = binary_deleted = 0
        binary_paths = set()
        for line in changes.splitlines():
            cols = line.split("\t")
            if len(cols) == 3:
                if cols[0] == "-":
                    binary_paths.add(cols[2])
                else:
                    added += int(cols[0])
                    deleted += int(cols[1])
        for m in re.finditer(r"^ (create|delete) mode \d+ (.+)$", changes, re.M):
            if m.group(2) in binary_paths:
                if m.group(1) == "create":
                    binary_added += 1
                else:
                    binary_deleted += 1
        login = login_of.get(sha, "")
        if is_bot(login):
            if not login:
                unattributed += 1
            continue
        total += 1
        r = row(login)
        r["commits"] += 1
        r["lines_added"] += added
        r["lines_deleted"] += deleted
        r["binary_added"] += binary_added
        r["binary_deleted"] += binary_deleted
        r["first_commit"] = r["first_commit"] or date
        r["last_commit"] = date
        for m in re.finditer(r"^Co-Authored-By:\s*(Claude|GPT|Gemini)\s+([^<]+?)\s*<", body, re.M | re.I):
            company = {"claude": "Anthropic", "gpt": "OpenAI", "gemini": "Google"}[m.group(1).lower()]
            name, _, version = m.group(2).rpartition(" ")
            if not name:
                name, version = version, ""
            key = (company, f"{m.group(1)} {name}", version)
            mr = models.setdefault(key, {"company": key[0], "model": key[1], "version": key[2], "commits": 0, "lines_added": 0, "lines_deleted": 0})
            mr["commits"] += 1
            mr["lines_added"] += added
            mr["lines_deleted"] += deleted

    merged = json.loads(run("gh", "pr", "list", "--repo", REPO, "--state", "merged", "--base", "main", "--limit", "5000", "--json", "author"))
    for pr in merged:
        login = (pr.get("author") or {}).get("login", "")
        if not is_bot(login) and not login.startswith("app/"):
            row(login)["prs"] += 1

    for login, r in people_rows.items():
        entry = people.get(login, {})
        r["real_name"] = entry.get("real_name") or None
        r["display_name"] = entry.get("display_name") or None
        if not r["display_name"] and entry.get("sync_github_name"):
            r["display_name"] = run("gh", "api", f"users/{login}", "--jq", ".name // empty").strip() or None

    out = {
        "schema": 1,
        "repo": REPO,
        "branch": "main",
        "head": head,
        "head_date": head_date,
        "commits": total,
        "unattributed_commits": unattributed,
        "contributors": list(people_rows.values()),
        "models": list(models.values()),
    }
    (HERE / "contributors.json").write_text(json.dumps(out, indent=2, ensure_ascii=False) + "\n")
    print(f"{len(people_rows)} contributors, {len(models)} models, {total} commits")


if __name__ == "__main__":
    main()
