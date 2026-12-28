CREATE TABLE "mention_pitches" (
	"id" uuid PRIMARY KEY DEFAULT gen_random_uuid() NOT NULL,
	"project_id" uuid NOT NULL,
	"prospect_id" uuid NOT NULL,
	"kind" text NOT NULL,
	"state" text DEFAULT 'draft' NOT NULL,
	"recipient" text,
	"recipient_name" text,
	"target_url" text NOT NULL,
	"subject" text DEFAULT '' NOT NULL,
	"body" text DEFAULT '' NOT NULL,
	"footer" text DEFAULT '' NOT NULL,
	"page_text" text,
	"consent_region" text,
	"checks" jsonb DEFAULT '[]'::jsonb NOT NULL,
	"content_hash" text NOT NULL,
	"approved_hash" text,
	"approved_at" timestamp with time zone,
	"revision" integer DEFAULT 1 NOT NULL,
	"origin" text NOT NULL,
	"writer_id" text,
	"write_state" text,
	"write_error" text,
	"write_model" text,
	"write_input_tokens" integer,
	"write_output_tokens" integer,
	"write_requested_at" timestamp with time zone,
	"write_started_at" timestamp with time zone,
	"write_finished_at" timestamp with time zone,
	"sent_at" timestamp with time zone,
	"sent_via" text,
	"sent_note" text,
	"skip_reason" text,
	"created_at" timestamp with time zone DEFAULT now() NOT NULL,
	"updated_at" timestamp with time zone DEFAULT now() NOT NULL
);
--> statement-breakpoint
ALTER TABLE "mention_prospects" ADD COLUMN "contacts" jsonb;--> statement-breakpoint
ALTER TABLE "mention_prospects" ADD COLUMN "contacts_state" text;--> statement-breakpoint
ALTER TABLE "mention_prospects" ADD COLUMN "contacts_checked_at" timestamp with time zone;--> statement-breakpoint
ALTER TABLE "outreach_settings" ADD COLUMN "sender" jsonb;--> statement-breakpoint
ALTER TABLE "mention_pitches" ADD CONSTRAINT "mention_pitches_project_id_projects_id_fk" FOREIGN KEY ("project_id") REFERENCES "public"."projects"("id") ON DELETE restrict ON UPDATE no action;--> statement-breakpoint
ALTER TABLE "mention_pitches" ADD CONSTRAINT "mention_pitches_prospect_id_mention_prospects_id_fk" FOREIGN KEY ("prospect_id") REFERENCES "public"."mention_prospects"("id") ON DELETE restrict ON UPDATE no action;--> statement-breakpoint
CREATE UNIQUE INDEX "mention_pitches_open_prospect_idx" ON "mention_pitches" USING btree ("prospect_id") WHERE "mention_pitches"."state" in ('draft', 'approved');--> statement-breakpoint
CREATE INDEX "mention_pitches_project_state_idx" ON "mention_pitches" USING btree ("project_id","state","updated_at");--> statement-breakpoint
CREATE INDEX "mention_pitches_write_queue_idx" ON "mention_pitches" USING btree ("write_state","write_requested_at");