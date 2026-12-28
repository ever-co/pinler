# Single-turn consumer answer observations

An analyst selects a buyer question, answer surface and project in the existing SearchApi operation. ChatGPT and Gemini return observations of their respective consumer experiences. A scheduled input saved without a surface continues to use Google AI Mode. The model API methods remain distinct in historical comparisons. This feature contributes two collection paths to [roadmap task T008](../001-research-roadmap/tasks.md).

## Acceptance

- Expose the supported surfaces through the installed provider manifest. Estimate and submit one search for the selected surface, with no continuation or retry. Each run preserves supplier search ID, capture time and answering model when reported. Supplier requests, account credits and monetary charges are separate measurements.
- ChatGPT requests web search and sends a country. Gemini sends its country parameter. Record the country's source and the language actually reported. Keep the project's intended language and any model-detected location separate. For city-level projects, support a two-letter country override.
- Analyze returned Markdown or readable text blocks. Preserve explicit references and their linked blocks, unknown and partial source coverage, and a completed search with no answer. A truncated answer can establish a positive finding. Its missing text cannot establish absence.
- The supplier returned a deprecation response for its Perplexity consumer endpoint. Omit that choice from the manifest and reject it during both estimation and execution. Its separate model API route retains its existing behavior.
