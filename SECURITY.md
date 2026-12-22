# Security policy

auto starts AI agents that can read and change files on your machine, so we take security reports seriously. Thank you for taking the time to report one.

## Supported versions

Fixes go into the latest minor release line. Please upgrade to it before reporting, if you can.

| Version | Supported |
|---|---|
| 0.5.x | Yes |
| older than 0.5 | No |

## Reporting a vulnerability

Please report it privately, not in a public issue, pull request or discussion.

1. Open the repository's **Security** tab and choose **Report a vulnerability**, or go straight to <https://github.com/leondavi/auto/security/advisories/new>.
2. Say what the problem is, the auto version (`auto --version`), your OS and agent CLI, and the steps or flow that show it. Remove secrets and paths you don't want shared.

If the **Report a vulnerability** button isn't there, contact the maintainer privately through GitHub ([@leondavi](https://github.com/leondavi)), or open an issue that only asks for a private way to send a report, with no details in it.

We will confirm we got your report, keep you posted while we work on it, and credit you in the advisory and the changelog unless you'd rather stay anonymous.

## What counts

In scope: problems in auto itself, such as:

- auto starting an agent with more permission than the flow, the settings or the command asked for (autonomy, `tools`, `allow_commands`);
- a way around a flow's folders or read-only folders that auto should have caught;
- a timer running work nobody approved: a changed flow, prompt, skill or config that still runs, or a timer started without approval;
- auto exposing credentials, tokens or private files, for example in run history, reports, logs or the dashboard;
- the dashboard answering anything beyond 127.0.0.1, or serving data or actions it shouldn't.

Out of scope: what an agent CLI does with its own permissions once auto started it as asked. Those limits are documented in [Where the protections end](docs/guides/safety.md#where-the-protections-end). Report a problem in an agent CLI to that CLI's maintainers.

## Checking a download

Every release file from 0.3.5 on has a signed build-provenance attestation, proof that this repository's release workflow built it from the tagged commit. Verify one with the GitHub CLI:

```bash
gh attestation verify <file> --repo leondavi/auto
```

See [Checking a download](docs/guides/safety.md#checking-a-download) for details and for older releases.
