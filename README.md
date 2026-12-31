# OMH Worker Watch

A small Windows Rust utility for checking four authorized OMH gateways. One machine runs it each minute; the UTC minute selects one of four workers. The gateway must return HTTP 200. Remote probes use configured OpenSSH aliases with strict host-key checking. Two consecutive failures for a worker produce one incident receipt. No model calls are made.

## Build and test

    rustc --edition=2021 -D warnings --test src/main.rs -o worker-watch-tests.exe
    .\worker-watch-tests.exe
    rustc --edition=2021 -D warnings -O src/main.rs -o worker-watch.exe

Run on a Windows machine with curl and OpenSSH. First exercise read-only probes using --dry-run one, --dry-run two, --dry-run three, or --dry-run four. Remote dry runs require the SSH alias variables below. A dry run creates no files and sends no alerts.

For scheduled use, set OMH_EXPECT_COMPUTERNAME and OMH_EXPECT_INBOX to the controller's hostname and private working directory. Set OMH_SSH_ALIAS_TWO, OMH_SSH_ALIAS_THREE and OMH_SSH_ALIAS_FOUR to trusted existing aliases. The optional integration must be supplied locally before a live run: OMH_PYTHON and OMH_NOTIFIER are absolute paths to the approved notifier runtime and script, and OMH_SLACK_USER is the expected alert identity. The checker does not accept or store Slack credentials. Keep configuration, records and binaries out of GitHub. Keep only one scheduled instance and use no overlapping runs. No internet access to any worker gateway is required.

This checker detects gateway reachability. It does not monitor chat, detect all OS failures, repair services, check shop records, or restart jobs. It cannot report while the controller is unavailable. GitHub builds and tests only; run live probes and the private notifier locally.
