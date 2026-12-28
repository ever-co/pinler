CREATE TABLE "content_page_rows" (
	"id" uuid PRIMARY KEY DEFAULT gen_random_uuid() NOT NULL,
	"set_id" uuid NOT NULL,
	"position" integer NOT NULL,
	"values" jsonb NOT NULL,
	"article_id" uuid,
	"created_at" timestamp with time zone DEFAULT now() NOT NULL
);
--> statement-breakpoint
CREATE TABLE "content_page_sets" (
	"id" uuid PRIMARY KEY DEFAULT gen_random_uuid() NOT NULL,
	"project_id" uuid NOT NULL,
	"name" text NOT NULL,
	"fields" jsonb NOT NULL,
	"headline_template" text NOT NULL,
	"meta_template" text NOT NULL,
	"body_template" text NOT NULL,
	"created_at" timestamp with time zone DEFAULT now() NOT NULL,
	"updated_at" timestamp with time zone DEFAULT now() NOT NULL,
	CONSTRAINT "content_page_sets_project_name" UNIQUE("project_id","name")
);
--> statement-breakpoint
ALTER TABLE "content_page_rows" ADD CONSTRAINT "content_page_rows_set_id_content_page_sets_id_fk" FOREIGN KEY ("set_id") REFERENCES "public"."content_page_sets"("id") ON DELETE cascade ON UPDATE no action;--> statement-breakpoint
ALTER TABLE "content_page_rows" ADD CONSTRAINT "content_page_rows_article_id_content_articles_id_fk" FOREIGN KEY ("article_id") REFERENCES "public"."content_articles"("id") ON DELETE set null ON UPDATE no action;--> statement-breakpoint
ALTER TABLE "content_page_sets" ADD CONSTRAINT "content_page_sets_project_id_projects_id_fk" FOREIGN KEY ("project_id") REFERENCES "public"."projects"("id") ON DELETE restrict ON UPDATE no action;--> statement-breakpoint
CREATE INDEX "content_page_rows_set_idx" ON "content_page_rows" USING btree ("set_id","position","id");--> statement-breakpoint
CREATE INDEX "content_page_sets_project_idx" ON "content_page_sets" USING btree ("project_id","created_at","id");