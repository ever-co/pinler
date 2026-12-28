CREATE TABLE "content_headlines" (
	"id" uuid PRIMARY KEY DEFAULT gen_random_uuid() NOT NULL,
	"project_id" uuid NOT NULL,
	"headline" text NOT NULL,
	"slug" text NOT NULL,
	"text_key" text NOT NULL,
	"brief" text,
	"keyword" text,
	"origin" text NOT NULL,
	"evidence" jsonb,
	"state" text NOT NULL,
	"prioritized" boolean DEFAULT false NOT NULL,
	"scheduled_at" timestamp with time zone,
	"decided_at" timestamp with time zone,
	"created_at" timestamp with time zone DEFAULT now() NOT NULL,
	"updated_at" timestamp with time zone DEFAULT now() NOT NULL
);
--> statement-breakpoint
CREATE TABLE "content_settings" (
	"project_id" uuid PRIMARY KEY NOT NULL,
	"revision" integer DEFAULT 1 NOT NULL,
	"audience" text DEFAULT '' NOT NULL,
	"cover" jsonb DEFAULT '[]'::jsonb NOT NULL,
	"avoid" jsonb DEFAULT '[]'::jsonb NOT NULL,
	"excluded_competitors" jsonb DEFAULT '[]'::jsonb NOT NULL,
	"language" text,
	"pace_count" integer DEFAULT 0 NOT NULL,
	"pace_period" text DEFAULT 'week' NOT NULL,
	"autopilot" boolean DEFAULT false NOT NULL,
	"created_at" timestamp with time zone DEFAULT now() NOT NULL,
	"updated_at" timestamp with time zone DEFAULT now() NOT NULL
);
--> statement-breakpoint
ALTER TABLE "content_headlines" ADD CONSTRAINT "content_headlines_project_id_projects_id_fk" FOREIGN KEY ("project_id") REFERENCES "public"."projects"("id") ON DELETE restrict ON UPDATE no action;--> statement-breakpoint
ALTER TABLE "content_settings" ADD CONSTRAINT "content_settings_project_id_projects_id_fk" FOREIGN KEY ("project_id") REFERENCES "public"."projects"("id") ON DELETE restrict ON UPDATE no action;--> statement-breakpoint
CREATE INDEX "content_headlines_project_state_idx" ON "content_headlines" USING btree ("project_id","state","created_at","id");--> statement-breakpoint
CREATE UNIQUE INDEX "content_headlines_open_slug" ON "content_headlines" USING btree ("project_id","slug") WHERE "content_headlines"."state" <> 'declined';--> statement-breakpoint
CREATE UNIQUE INDEX "content_headlines_open_text" ON "content_headlines" USING btree ("project_id","text_key") WHERE "content_headlines"."state" <> 'declined';