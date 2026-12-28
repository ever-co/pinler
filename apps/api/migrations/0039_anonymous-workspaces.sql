CREATE TABLE "anonymous_workspaces" (
	"id" uuid PRIMARY KEY DEFAULT gen_random_uuid() NOT NULL,
	"user_id" text,
	"tenant" text,
	"client_key" text NOT NULL,
	"challenge" text NOT NULL,
	"projects_started" integer DEFAULT 0 NOT NULL,
	"runs_started" integer DEFAULT 0 NOT NULL,
	"created_at" timestamp with time zone DEFAULT now() NOT NULL,
	"expires_at" timestamp with time zone NOT NULL,
	CONSTRAINT "anonymous_workspaces_user_id_unique" UNIQUE("user_id"),
	CONSTRAINT "anonymous_workspaces_tenant_unique" UNIQUE("tenant"),
	CONSTRAINT "anonymous_workspaces_challenge_unique" UNIQUE("challenge")
);
--> statement-breakpoint
ALTER TABLE "auth_users" ADD COLUMN "is_anonymous" boolean DEFAULT false NOT NULL;--> statement-breakpoint
ALTER TABLE "anonymous_workspaces" ADD CONSTRAINT "anonymous_workspaces_user_id_auth_users_id_fk" FOREIGN KEY ("user_id") REFERENCES "public"."auth_users"("id") ON DELETE cascade ON UPDATE no action;--> statement-breakpoint
CREATE INDEX "anonymous_workspaces_client_idx" ON "anonymous_workspaces" USING btree ("client_key","created_at");--> statement-breakpoint
CREATE INDEX "anonymous_workspaces_expiry_idx" ON "anonymous_workspaces" USING btree ("expires_at");