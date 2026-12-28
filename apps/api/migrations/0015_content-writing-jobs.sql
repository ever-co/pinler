CREATE TABLE "content_writing_jobs" (
	"id" uuid PRIMARY KEY DEFAULT gen_random_uuid() NOT NULL,
	"project_id" uuid NOT NULL,
	"headline_id" uuid NOT NULL,
	"writer_id" text NOT NULL,
	"state" text DEFAULT 'queued' NOT NULL,
	"error" text,
	"article_id" uuid,
	"model" text,
	"input_tokens" integer,
	"output_tokens" integer,
	"requested_at" timestamp with time zone DEFAULT now() NOT NULL,
	"started_at" timestamp with time zone,
	"finished_at" timestamp with time zone,
	CONSTRAINT "content_writing_jobs_headline" UNIQUE("headline_id")
);
--> statement-breakpoint
ALTER TABLE "content_writing_jobs" ADD CONSTRAINT "content_writing_jobs_project_id_projects_id_fk" FOREIGN KEY ("project_id") REFERENCES "public"."projects"("id") ON DELETE restrict ON UPDATE no action;--> statement-breakpoint
ALTER TABLE "content_writing_jobs" ADD CONSTRAINT "content_writing_jobs_headline_id_content_headlines_id_fk" FOREIGN KEY ("headline_id") REFERENCES "public"."content_headlines"("id") ON DELETE restrict ON UPDATE no action;--> statement-breakpoint
ALTER TABLE "content_writing_jobs" ADD CONSTRAINT "content_writing_jobs_article_id_content_articles_id_fk" FOREIGN KEY ("article_id") REFERENCES "public"."content_articles"("id") ON DELETE restrict ON UPDATE no action;--> statement-breakpoint
CREATE INDEX "content_writing_jobs_state_idx" ON "content_writing_jobs" USING btree ("state","requested_at");