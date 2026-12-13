# GitHub Issues

Use `gh` from the repo root. Before the first issue creation in each session,
verify `gh repo view --json nameWithOwner` returns `nollidnosnhoj/winwideman`.
If the target differs, confirm it with the user before publishing.

## Issues and specs

- Publish with `gh issue create --title "..." --body-file <path>`.
- Fetch with `gh issue view <n> --json number,title,body,labels,comments`.
- List with `gh issue list --state open` and filter with `--label` as needed.
- Comment with `gh issue comment <n> --body "..."`.
- Apply or remove labels with `gh issue edit <n> --add-label "..."` or `--remove-label "..."`.
- Post the closing explanation as a comment before running `gh issue close <n>`.

## Relationships

Use `gh issue create --parent <parent>` or `gh issue edit <parent> --add-sub-issue <child>`.
If unavailable, add `Part of #<parent>` to the child and link it in the parent's task list.

Use `gh issue edit <child> --add-blocked-by <blocker>` for dependencies.
If unavailable, record `Blocked by: #<n>, #<n>` at the top of the child.
A ticket is unblocked when all blockers are closed. Check native open blockers with
`gh api repos/{owner}/{repo}/issues/<n> --jq .issue_dependencies_summary.blocked_by`.

## Pull requests

**PRs as a request surface: no.**

For an ambiguous number, try `gh pr view <n>` and then `gh issue view <n>`.

## Wayfinding

Use one `wayfinder:map` issue with Notes, Decisions so far, and Fog sections.
Link child issues in map order and label each `wayfinder:research`,
`wayfinder:prototype`, `wayfinder:grilling`, or `wayfinder:task`.
Choose the first open, unassigned, unblocked child. Claim it with
`gh issue edit <n> --add-assignee @me` before starting work.
Comment with the answer, close the child, and add a summary and link to Decisions so far.
