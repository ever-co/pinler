CREATE TABLE "content_tool_jobs" (
	"id" uuid PRIMARY KEY DEFAULT gen_random_uuid() NOT NULL,
	"project_id" uuid NOT NULL,
	"article_id" uuid NOT NULL,
	"writer_id" text NOT NULL,
	"description" text NOT NULL,
	"height" integer,
	"revision" integer NOT NULL,
	"state" text DEFAULT 'queued' NOT NULL,
	"error" text,
	"checks" jsonb DEFAULT '[]'::jsonb NOT NULL,
	"saved_revision" integer,
	"model" text,
	"input_tokens" integer,
	"output_tokens" integer,
	"requested_at" timestamp with time zone DEFAULT now() NOT NULL,
	"started_at" timestamp with time zone,
	"finished_at" timestamp with time zone,
	CONSTRAINT "content_tool_jobs_article" UNIQUE("article_id")
);
--> statement-breakpoint
ALTER TABLE "content_tool_jobs" ADD CONSTRAINT "content_tool_jobs_project_id_projects_id_fk" FOREIGN KEY ("project_id") REFERENCES "public"."projects"("id") ON DELETE restrict ON UPDATE no action;--> statement-breakpoint
ALTER TABLE "content_tool_jobs" ADD CONSTRAINT "content_tool_jobs_article_id_content_articles_id_fk" FOREIGN KEY ("article_id") REFERENCES "public"."content_articles"("id") ON DELETE restrict ON UPDATE no action;--> statement-breakpoint
CREATE INDEX "content_tool_jobs_state_idx" ON "content_tool_jobs" USING btree ("state","requested_at");