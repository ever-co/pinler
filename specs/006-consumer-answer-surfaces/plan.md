# Implementation plan

Extend the installed SearchApi answer operation and its manifest-driven form. Use the existing authorization, quota, credentials and retry policy for jobs. The adapter submits one HTTP search for each execution and never initiates a second turn. Keep the Google AI Mode default for inputs recorded before this selector existed.

Map each surface's country field explicitly. Consumer requests carry the question verbatim after input validation. Archive the answering model, returned country parameters and available response language. Omit conversation state, credentials, uncited retrieval results and follow-up prompts. Reuse the shared answer analysis and citation parser for supported, missing, empty and malformed reference lists.

Verify the publisher shapes with synthetic responses at the provider entry point. Use account receipts separately for claims about actual supplier availability, credits and received answers. [ChatGPT contract](https://www.searchapi.io/docs/chatgpt-api) · [Gemini contract](https://www.searchapi.io/docs/gemini-api)
