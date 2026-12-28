# Link sign-in methods to a workspace account

A user who already owns a verified Pinler account can connect another sign-in provider, then use it to return to the same projects. A matching email address alone never joins accounts. A workspace key cannot manage a person's credentials.

- The signed-in user can see their connected methods and which ones they can disconnect. The list contains local record identifiers and provider names.
- Connecting a provider requires a fresh verified session, explicit user action and the normal provider consent round trip. An identity already attached to another user cannot be reassigned.
- Methods that cannot independently confirm an email address can sign in after an explicit connection by the verified account holder. They cannot create new accounts from unverified email claims.
- A user can disconnect a federated method while preserving another usable way to sign in. Concurrent requests must preserve that rule. Password credentials use the password recovery flow.
