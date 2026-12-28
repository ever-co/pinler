CREATE TABLE "provider_connections" (
	"tenant" text NOT NULL,
	"provider_id" text NOT NULL,
	"enabled" boolean DEFAULT true NOT NULL,
	"sealed_credentials" text,
	"configured_at" timestamp with time zone,
	"state_hash" text,
	"sealed_verifier" text,
	"state_expires_at" timestamp with time zone,
	CONSTRAINT "provider_connections_tenant_provider_id_pk" PRIMARY KEY("tenant","provider_id")
);
