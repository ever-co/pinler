# What an agent reads from the site-data tools

The old app had none of these tools, so nothing here comes from the branch `old`. `tools.json` is what the module
`site-data` answers over MCP, call by call, on the made-up source of `ever-pinler-site-source-api` as on the day of
`TEST_NOW`; the test `crates/api/tests/site_data_tools.rs` makes the calls and checks the answers. Ids are numbered
marks such as `<id:3>`; equal ids keep equal marks.

When an answer changes on purpose, the test fails and writes `tools.json.new` beside the file. Read the difference, then
put the new file in the place of the old one in the same pull request as the change.
