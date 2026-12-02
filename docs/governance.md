# Governance and Branch Protection

## Current maintainer model (sole founder)

Initially, `@aasul` is the sole upstream maintainer and code owner of `Ropix-Engine/ropix-assets` (configured in `.github/CODEOWNERS`).

- Ordinary external contributors work via public forks and pull requests and do not receive direct write access to `Ropix-Engine/ropix-assets`.
- The founder also uses pull requests for changes targeting `main`.

## Active repository rulesets

Four repository-level rulesets protect `Ropix-Engine/ropix-assets` on GitHub Free:

1. **Main Branch Integrity** (Branches: default branch, Active)
   - Restrict deletions, block force pushes, require linear history.
   - No routine bypass permissions.
2. **Pull Requests and CI** (Branches: default branch, Active)
   - Require a pull request before merging, require conversation resolution, require squash merging, require passing public CI status checks.
   - Required approving reviews is initially `0` because the sole founder cannot self-approve PRs on GitHub, while only repository maintainers can merge.
   - No routine bypass permissions.
3. **Release Tag Creation** (Tags: `v*`, Active)
   - Restrict tag creations.
   - Narrow bypass granted only to the repository admin role (founder / authorized release maintainer).
4. **Release Tag Immutability** (Tags: `v*`, Active)
   - Restrict tag updates and deletions.
   - No routine bypass permissions. Kept separate from tag creation so creating a release tag never grants permission to rewrite or delete an existing tag.

## Activating future maintainer mode

When additional trusted upstream maintainers join the project:

1. Add the new maintainers to `.github/CODEOWNERS` for the paths they own.
2. Create a separate branch ruleset named **Pull Request Approvals** targeting the default branch with:
   - Require a pull request before merging
   - Required approving reviews: `1`
   - Require review from Code Owners: enabled
   - Dismiss stale pull request approvals on new pushes: enabled
   - Require approval of the most recent reviewable push: enabled
3. Keep **Main Branch Integrity** and **Pull Requests and CI** unchanged with zero bypasses so no approval bypass can weaken linear history, force-push protection, or required CI checks.
4. If the founder ever needs an emergency pull-request-only approval bypass, scope it exclusively to the **Pull Request Approvals** ruleset (pull requests only), never to integrity or CI rulesets.
