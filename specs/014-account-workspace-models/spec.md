# Use Ever SI with a signed-in account’s research workspace

A researcher who signs in with Ever ID or another verified method can ask questions of a model that their operator assigned to the active research workspace. As a researcher, I can also review existing evidence through direct commands before a model is configured.

## Acceptance scenarios

1. Two accounts open their own projects. Each can find its own workspace reference and read its recent research. The references differ for separate workspaces.
2. An operator binds a model to one reference. That account can enable model questions for its project. The other account retains direct research and cannot access the first project or use its model.
3. An analyst chooses to send a question. The model selects a supported research operation. Pinler reads the answer from the analyst’s current project and links its saved evidence. Without consent the model receives no questions.
4. An invalid or missing workspace entry leaves direct research available. A workspace-key user continues to use the profile assigned to that key’s fingerprint.

Success requires one opted-in request to the selected test model and zero model requests from denied operations. The response links to evidence already saved in the authorized project.
