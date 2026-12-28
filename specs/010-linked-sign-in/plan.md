# Delivery plan

Use the existing Better Auth OAuth state, PKCE, client callback and account association. Keep implicit linking off. Keep one source of truth for configured methods. Read the current user and linked methods through the Nest account boundary. Serialize disconnect decisions by locking the account owner in Drizzle. The React account screen returns to the same origin after consent.

Exercise the actual application with locally controlled issuer and supplier responses. Verify consent, sign-in to the same stored project, cancelled consent, expiry, concurrent changes, disabled providers and workspace-key isolation.
