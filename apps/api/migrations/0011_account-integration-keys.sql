CREATE TABLE "account_integration_keys" (
	"id" uuid PRIMARY KEY DEFAULT gen_random_uuid() NOT NULL,
	"user_id" text NOT NULL,
	"tenant" text NOT NULL,
	"name" text NOT NULL,
	"scope" text NOT NULL,
	"digest" text NOT NULL,
	"created_at" timestamp with time zone DEFAULT now() NOT NULL,
	"expires_at" timestamp with time zone NOT NULL,
	"revoked_at" timestamp with time zone,
	CONSTRAINT "account_integration_keys_digest_unique" UNIQUE("digest"),
	CONSTRAINT "account_integration_keys_scope_check" CHECK ("account_integration_keys"."scope" in ('read','research'))
);
--> statement-breakpoint
ALTER TABLE "account_integration_keys" ADD CONSTRAINT "account_integration_keys_user_id_auth_users_id_fk" FOREIGN KEY ("user_id") REFERENCES "public"."auth_users"("id") ON DELETE cascade ON UPDATE no action;--> statement-breakpoint
CREATE INDEX "account_integration_keys_owner_idx" ON "account_integration_keys" USING btree ("user_id","created_at");