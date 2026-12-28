CREATE TABLE "outreach_replies" (
	"id" uuid PRIMARY KEY DEFAULT gen_random_uuid() NOT NULL,
	"thread_id" uuid NOT NULL,
	"project_id" uuid NOT NULL,
	"text" text NOT NULL,
	"received_at" timestamp with time zone NOT NULL,
	"origin" text NOT NULL,
	"requests" jsonb DEFAULT '[]'::jsonb NOT NULL,
	"created_at" timestamp with time zone DEFAULT now() NOT NULL,
	"updated_at" timestamp with time zone DEFAULT now() NOT NULL
);
--> statement-breakpoint
CREATE TABLE "outreach_threads" (
	"id" uuid PRIMARY KEY DEFAULT gen_random_uuid() NOT NULL,
	"project_id" uuid NOT NULL,
	"prospect_id" uuid NOT NULL,
	"opening_pitch_id" uuid NOT NULL,
	"recipient" text,
	"recipient_name" text,
	"state" text DEFAULT 'sent' NOT NULL,
	"reasons" jsonb DEFAULT '[]'::jsonb NOT NULL,
	"follow_ups_sent" integer DEFAULT 0 NOT NULL,
	"last_outgoing_at" timestamp with time zone,
	"last_incoming_at" timestamp with time zone,
	"note" text,
	"revision" integer DEFAULT 1 NOT NULL,
	"created_at" timestamp with time zone DEFAULT now() NOT NULL,
	"updated_at" timestamp with time zone DEFAULT now() NOT NULL
);
--> statement-breakpoint
ALTER TABLE "mention_pitches" ADD COLUMN "thread_id" uuid;--> statement-breakpoint
ALTER TABLE "mention_pitches" ADD COLUMN "purpose" text DEFAULT 'pitch' NOT NULL;--> statement-breakpoint
ALTER TABLE "outreach_settings" ADD COLUMN "follow_up_days" integer DEFAULT 5 NOT NULL;--> statement-breakpoint
ALTER TABLE "outreach_settings" ADD COLUMN "follow_up_limit" integer DEFAULT 2 NOT NULL;--> statement-breakpoint
ALTER TABLE "outreach_replies" ADD CONSTRAINT "outreach_replies_thread_id_outreach_threads_id_fk" FOREIGN KEY ("thread_id") REFERENCES "public"."outreach_threads"("id") ON DELETE restrict ON UPDATE no action;--> statement-breakpoint
ALTER TABLE "outreach_replies" ADD CONSTRAINT "outreach_replies_project_id_projects_id_fk" FOREIGN KEY ("project_id") REFERENCES "public"."projects"("id") ON DELETE restrict ON UPDATE no action;--> statement-breakpoint
ALTER TABLE "outreach_threads" ADD CONSTRAINT "outreach_threads_project_id_projects_id_fk" FOREIGN KEY ("project_id") REFERENCES "public"."projects"("id") ON DELETE restrict ON UPDATE no action;--> statement-breakpoint
ALTER TABLE "outreach_threads" ADD CONSTRAINT "outreach_threads_prospect_id_mention_prospects_id_fk" FOREIGN KEY ("prospect_id") REFERENCES "public"."mention_prospects"("id") ON DELETE restrict ON UPDATE no action;--> statement-breakpoint
ALTER TABLE "outreach_threads" ADD CONSTRAINT "outreach_threads_opening_pitch_id_mention_pitches_id_fk" FOREIGN KEY ("opening_pitch_id") REFERENCES "public"."mention_pitches"("id") ON DELETE restrict ON UPDATE no action;--> statement-breakpoint
CREATE INDEX "outreach_replies_thread_idx" ON "outreach_replies" USING btree ("thread_id","received_at");--> statement-breakpoint
CREATE UNIQUE INDEX "outreach_threads_opening_pitch_idx" ON "outreach_threads" USING btree ("opening_pitch_id");--> statement-breakpoint
CREATE INDEX "outreach_threads_project_state_idx" ON "outreach_threads" USING btree ("project_id","state","updated_at");--> statement-breakpoint
CREATE INDEX "outreach_threads_prospect_idx" ON "outreach_threads" USING btree ("prospect_id");--> statement-breakpoint
ALTER TABLE "mention_pitches" ADD CONSTRAINT "mention_pitches_thread_id_outreach_threads_id_fk" FOREIGN KEY ("thread_id") REFERENCES "public"."outreach_threads"("id") ON DELETE restrict ON UPDATE no action;--> statement-breakpoint
CREATE INDEX "mention_pitches_thread_idx" ON "mention_pitches" USING btree ("thread_id");