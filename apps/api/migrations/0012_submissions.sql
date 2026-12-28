CREATE TABLE "product_profiles" (
	"project_id" uuid PRIMARY KEY NOT NULL,
	"revision" integer DEFAULT 1 NOT NULL,
	"name" text NOT NULL,
	"kind" text NOT NULL,
	"summary" text NOT NULL,
	"description" text NOT NULL,
	"website_url" text,
	"repository_url" text,
	"license" text,
	"pricing" text NOT NULL,
	"open_source" boolean NOT NULL,
	"categories" jsonb DEFAULT '[]'::jsonb NOT NULL,
	"facts" jsonb,
	"facts_read_at" timestamp with time zone,
	"created_at" timestamp with time zone DEFAULT now() NOT NULL,
	"updated_at" timestamp with time zone DEFAULT now() NOT NULL
);
--> statement-breakpoint
CREATE TABLE "submission_events" (
	"id" uuid PRIMARY KEY DEFAULT gen_random_uuid() NOT NULL,
	"submission_id" uuid NOT NULL,
	"kind" text NOT NULL,
	"state" text NOT NULL,
	"detail" jsonb DEFAULT '{}'::jsonb NOT NULL,
	"created_at" timestamp with time zone DEFAULT now() NOT NULL
);
--> statement-breakpoint
CREATE TABLE "submissions" (
	"id" uuid PRIMARY KEY DEFAULT gen_random_uuid() NOT NULL,
	"project_id" uuid NOT NULL,
	"destination_id" text NOT NULL,
	"destination_revision" integer NOT NULL,
	"profile_revision" integer NOT NULL,
	"state" text DEFAULT 'draft' NOT NULL,
	"route" text,
	"section" text,
	"entry_override" text,
	"change" jsonb NOT NULL,
	"content_hash" text NOT NULL,
	"problems" jsonb DEFAULT '[]'::jsonb NOT NULL,
	"sections" jsonb DEFAULT '[]'::jsonb NOT NULL,
	"request_key" text,
	"approved_hash" text,
	"approved_at" timestamp with time zone,
	"receipt" jsonb,
	"error" text,
	"last_checked_at" timestamp with time zone,
	"created_at" timestamp with time zone DEFAULT now() NOT NULL,
	"updated_at" timestamp with time zone DEFAULT now() NOT NULL,
	CONSTRAINT "submissions_project_request_key" UNIQUE("project_id","request_key")
);
--> statement-breakpoint
ALTER TABLE "product_profiles" ADD CONSTRAINT "product_profiles_project_id_projects_id_fk" FOREIGN KEY ("project_id") REFERENCES "public"."projects"("id") ON DELETE restrict ON UPDATE no action;--> statement-breakpoint
ALTER TABLE "submission_events" ADD CONSTRAINT "submission_events_submission_id_submissions_id_fk" FOREIGN KEY ("submission_id") REFERENCES "public"."submissions"("id") ON DELETE restrict ON UPDATE no action;--> statement-breakpoint
ALTER TABLE "submissions" ADD CONSTRAINT "submissions_project_id_projects_id_fk" FOREIGN KEY ("project_id") REFERENCES "public"."projects"("id") ON DELETE restrict ON UPDATE no action;--> statement-breakpoint
CREATE INDEX "submission_events_submission_idx" ON "submission_events" USING btree ("submission_id","created_at","id");--> statement-breakpoint
CREATE INDEX "submissions_project_updated_idx" ON "submissions" USING btree ("project_id","updated_at","id");--> statement-breakpoint
CREATE UNIQUE INDEX "submissions_open_destination" ON "submissions" USING btree ("project_id","destination_id") WHERE "submissions"."state" not in ('declined', 'failed', 'skipped', 'withdrawn', 'removed');