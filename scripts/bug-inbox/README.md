# Cockpit error inbox

Open **Ctrl+Shift+E** in Cockpit desktop, or enter `/diagnostico`. Choose **Cockpit inbox · GitHub**. The GitHub CLI must be signed in to github.com with an approved account that can run the upstream workflow. First access may take a minute. Select an app and a platform to narrow the list. The first page refreshes every minute. Additional pages use a stable snapshot. Refresh to load new incidents.

The inbox groups occurrences by app, platform, version, component, code, line and exit status. It shows counts and the first and last observed times. Version `0.0.0` indicates an unknown version. Reports are diagnostic signals from clients. They can be incomplete, delayed or fabricated. Confirm a failure before acting on it.

## Reporting

- Enable crash reporting in desktop privacy settings. Usage metrics are independent. New OS crash records for other suite applications require the separate suite switch.
- Enable mobile reporting independently in each Cockpit client. Read [the privacy guide](../../PRIVACY.md) for fields and limits.
- The public ingestion route accepts only a bounded, validated array of enumerated metadata. Clients send up to 64 events and retry the same IDs when a request fails. Invalid payloads return HTTP 400. The service limits requests by IP and returns HTTP 429 for excess traffic.
- GitHub verifies reader access. Incident data lives in Cockpit's managed service. Never file a public issue with raw error logs, chat transcripts, credentials or customer data.

## Maintenance

From the repository root, run `node --test scripts/bug-inbox/worker.test.mjs` with a Node release that includes node:sqlite. The Rust test suite exercises the desktop outbox offline. With a moderator account, `cargo test -p orchestrator-runtime verified_reader_can_filter_live_reports -- --ignored` dispatches the access workflow and checks the live inbox and private release lookup.

Use `wrangler deploy --config scripts/bug-inbox/wrangler.toml` from the managed account. Preserve the Durable Object binding, migration history and object name during upgrades. Keep the endpoint consistent in desktop, mobile and the GitHub workflow. Only the first attempt of a workflow dispatch on upstream main is accepted. The service verifies the signed GitHub token, repository ID, workflow path, ref, actor ID, times and random challenge. It stores a hash of the reader secret and an eight-hour expiry. Only Cockpit holds the reader secret in memory.

When roles change, update the numeric GitHub account IDs in `wrangler.toml` and the desktop check in `crates/runtime/src/incident_inbox/mod.rs`. Deploy server revocations first. The service checks the current allowlist on every read, including existing sessions. Removing write access prevents new workflow dispatches. Removing the ID from the deployed allowlist blocks previously granted access too.
