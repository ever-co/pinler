CREATE TABLE "actions" (
	"id" uuid PRIMARY KEY DEFAULT gen_random_uuid() NOT NULL,
	"project_id" uuid NOT NULL,
	"run_id" uuid NOT NULL,
	"ordinal" integer NOT NULL,
	"title" text NOT NULL,
	"reason" text NOT NULL,
	"evidence" jsonb NOT NULL,
	"priority" text DEFAULT 'medium' NOT NULL,
	"status" text DEFAULT 'open' NOT NULL,
	"owner" text,
	"external_ref" text,
	"verification_run_id" uuid,
	"created_at" timestamp with time zone DEFAULT now() NOT NULL,
	"updated_at" timestamp with time zone DEFAULT now() NOT NULL,
	CONSTRAINT "actions_run_ordinal" UNIQUE("run_id","ordinal")
);
--> statement-breakpoint
CREATE TABLE "watchlist" (
	"id" uuid PRIMARY KEY DEFAULT gen_random_uuid() NOT NULL,
	"project_id" uuid NOT NULL,
	"name" text NOT NULL,
	"kind" text NOT NULL,
	"provider_id" text NOT NULL,
	"capability" text NOT NULL,
	"input" jsonb NOT NULL,
	"created_at" timestamp with time zone DEFAULT now() NOT NULL
);
--> statement-breakpoint
ALTER TABLE "actions" ADD CONSTRAINT "actions_project_id_projects_id_fk" FOREIGN KEY ("project_id") REFERENCES "public"."projects"("id") ON DELETE no action ON UPDATE no action;--> statement-breakpoint
ALTER TABLE "actions" ADD CONSTRAINT "actions_run_id_research_runs_id_fk" FOREIGN KEY ("run_id") REFERENCES "public"."research_runs"("id") ON DELETE no action ON UPDATE no action;--> statement-breakpoint
ALTER TABLE "actions" ADD CONSTRAINT "actions_verification_run_id_research_runs_id_fk" FOREIGN KEY ("verification_run_id") REFERENCES "public"."research_runs"("id") ON DELETE no action ON UPDATE no action;--> statement-breakpoint
ALTER TABLE "watchlist" ADD CONSTRAINT "watchlist_project_id_projects_id_fk" FOREIGN KEY ("project_id") REFERENCES "public"."projects"("id") ON DELETE no action ON UPDATE no action;--> statement-breakpoint
CREATE INDEX "actions_project_status_idx" ON "actions" USING btree ("project_id","status","created_at");--> statement-breakpoint
CREATE INDEX "watchlist_project_created_idx" ON "watchlist" USING btree ("project_id","created_at","id");--> statement-breakpoint
INSERT INTO "actions" ("project_id", "run_id", "ordinal", "title", "reason", "evidence", "priority", "created_at", "updated_at")
SELECT r.project_id, r.id, (item.ordinality - 1)::integer, item.value->>'title', item.value->>'reason',
       item.value->'evidence', COALESCE(item.value->>'priority', 'medium'), r.completed_at, r.completed_at
FROM research_runs AS r
CROSS JOIN LATERAL jsonb_array_elements(r.recommendations) WITH ORDINALITY AS item(value, ordinality)
WHERE r.status = 'completed'
ON CONFLICT (run_id, ordinal) DO NOTHING;
