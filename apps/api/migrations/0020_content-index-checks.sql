CREATE TABLE "content_index_checks" (
	"id" uuid PRIMARY KEY DEFAULT gen_random_uuid() NOT NULL,
	"project_id" uuid NOT NULL,
	"article_id" uuid NOT NULL,
	"url" text NOT NULL,
	"state" text DEFAULT 'waiting' NOT NULL,
	"started_at" timestamp with time zone DEFAULT now() NOT NULL,
	"checks" integer DEFAULT 0 NOT NULL,
	"attempts" integer DEFAULT 0 NOT NULL,
	"available_at" timestamp with time zone DEFAULT now() NOT NULL,
	"lease" uuid,
	"verdict" text,
	"coverage" text,
	"last_crawl_at" timestamp with time zone,
	"report_url" text,
	"error" text,
	"checked_at" timestamp with time zone,
	"created_at" timestamp with time zone DEFAULT now() NOT NULL,
	"updated_at" timestamp with time zone DEFAULT now() NOT NULL
);
--> statement-breakpoint
ALTER TABLE "content_index_checks" ADD CONSTRAINT "content_index_checks_project_id_projects_id_fk" FOREIGN KEY ("project_id") REFERENCES "public"."projects"("id") ON DELETE restrict ON UPDATE no action;--> statement-breakpoint
ALTER TABLE "content_index_checks" ADD CONSTRAINT "content_index_checks_article_id_content_articles_id_fk" FOREIGN KEY ("article_id") REFERENCES "public"."content_articles"("id") ON DELETE restrict ON UPDATE no action;--> statement-breakpoint
CREATE UNIQUE INDEX "content_index_checks_article_url" ON "content_index_checks" USING btree ("article_id","url");--> statement-breakpoint
CREATE INDEX "content_index_checks_state_idx" ON "content_index_checks" USING btree ("state","available_at");--> statement-breakpoint
CREATE INDEX "content_index_checks_project_idx" ON "content_index_checks" USING btree ("project_id","created_at","id");