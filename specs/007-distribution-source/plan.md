# Implementation plan

Build the opt-in archive from an identified first-party source snapshot before compiling the application. Package the input needed for a new clean build, including installation and distribution scripts. Record the snapshot identity and a digest that the operator can verify. Keep untracked files, operator configuration, database contents, build caches and generated dependencies outside the archive.

Serve the resulting file at a fixed same-origin path in the selected web image. Use the existing signed-out and workspace layouts for the link. The default image must have no bundle or active source link. Existing API, worker and MCP commands, Drizzle migrations and provider metering continue to use their normal paths.

Test a selected build and a default build separately. Fetch the file without authentication, compare it with the build artifact, inspect its members and rebuild from the received bytes. Exercise the source link with and without a session and reopen a saved research observation. Verify the image notice inventory after packaging. Check source availability for the delivered image separately from the maintainer’s decision to publish a repository. [Distribution guide](../../docs/distribution.md)
