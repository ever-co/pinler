# Local file alert sink

From the repository root, run `npm pack ./packages/plugins/alert-file` to create an installable tarball. Install it as a dependency of the API runtime. The package has no third-party runtime dependencies.

List the installed package name in `PINLER_ALERT_SINK_MODULES`. Set `PINLER_ALERT_FILE_DIR` to an absolute directory accessible only to the API operator, on a filesystem supporting hard links. Grant the sink ID `local-file` to the desired tenant through `PINLER_ALERT_SINK_GRANTS`. A project member can then select **Local file receipts** when creating an alert rule.

The repository Compose image also includes the module at `/srv/packages/plugins/alert-file/index.mjs`. Set `PINLER_ALERT_SINK_MODULES` to that path to enable it in the API container. Mount a persistent receipt directory writable by the container's `node` user and set `PINLER_ALERT_FILE_DIR` to its container path.

Each delivered event creates a JSON receipt at `<directory>/<project UUID>/<alert UUID>.json`. Repeated deliveries of the same event reuse its receipt. Directory permissions on Windows come from the operator’s ACLs. The sink runs with the API process permissions.
