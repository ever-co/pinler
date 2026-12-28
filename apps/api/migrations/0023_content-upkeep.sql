CREATE TABLE "content_article_clicks" (
	"article_id" uuid PRIMARY KEY NOT NULL,
	"url" text NOT NULL,
	"clicks" integer NOT NULL,
	"impressions" integer NOT NULL,
	"previous_clicks" integer NOT NULL,
	"previous_impressions" integer NOT NULL,
	"read_at" timestamp with time zone NOT NULL
);
--> statement-breakpoint
CREATE TABLE "content_link_refreshes" (
	"id" uuid PRIMARY KEY DEFAULT gen_random_uuid() NOT NULL,
	"project_id" uuid NOT NULL,
	"trigger" text NOT NULL,
	"sitemap_pages" integer NOT NULL,
	"search_pages" integer NOT NULL,
	"added" integer NOT NULL,
	"missing" integer NOT NULL,
	"returned" integer NOT NULL,
	"notes" jsonb DEFAULT '[]'::jsonb NOT NULL,
	"created_at" timestamp with time zone DEFAULT now() NOT NULL
);
--> statement-breakpoint
ALTER TABLE "content_link_pages" ADD COLUMN "missing_since" timestamp with time zone;--> statement-breakpoint
ALTER TABLE "content_settings" ADD COLUMN "link_refresh_days" integer DEFAULT 0 NOT NULL;--> statement-breakpoint
ALTER TABLE "content_settings" ADD COLUMN "link_refresh_due_at" timestamp with time zone;--> statement-breakpoint
ALTER TABLE "content_article_clicks" ADD CONSTRAINT "content_article_clicks_article_id_content_articles_id_fk" FOREIGN KEY ("article_id") REFERENCES "public"."content_articles"("id") ON DELETE restrict ON UPDATE no action;--> statement-breakpoint
ALTER TABLE "content_link_refreshes" ADD CONSTRAINT "content_link_refreshes_project_id_projects_id_fk" FOREIGN KEY ("project_id") REFERENCES "public"."projects"("id") ON DELETE restrict ON UPDATE no action;--> statement-breakpoint
CREATE INDEX "content_link_refreshes_project_idx" ON "content_link_refreshes" USING btree ("project_id","created_at","id");